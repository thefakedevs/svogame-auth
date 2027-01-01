use std::io::Cursor;
use std::sync::Arc;

use auth::entities::PlayerReport;
use sea_orm::{ConnectionTrait, DatabaseBackend, EntityTrait, Statement};
use serial_test::serial;
use tokio::sync::Barrier;
use uuid::Uuid;

use super::support::{LiveApp, load_b6_fixture, make_flashback_zip, sha256_hex};

const REPORT_ID: &str = "f350662d-1771-464e-81ef-83c9ad7e0d80";
const MATCH_ID: &str = "89091488-8eb7-426c-b844-5073d12aefed";
const RECORDING_ID: &str = "fae51006-bf1e-4f06-9b17-51fd6e460d0a";
const REPORTER: &str = "10000000-0000-4000-8000-000000000001";
const REPORTED: &str = "10000000-0000-4000-8000-000000000002";

#[tokio::test]
#[ignore = "requires isolated loopback PostgreSQL, RustFS and SVO_STAGE6_B6_ZIP"]
#[serial]
async fn real_b6_multipart_races_and_lost_response() {
    let app = LiveApp::spawn(None).await;
    verify_postgres_types(&app).await;
    let admin = app.issue_user_token("Stage6LiveAdmin", true).await;
    let ordinary = app.issue_user_token("Stage6LiveUser", false).await;
    let suffix = Uuid::new_v4().simple().to_string()[..8].to_string();
    let owner_name = format!("stage6-owner-{suffix}");
    let owner = app.create_service_token(&admin, &owner_name).await;
    let bytes = load_b6_fixture();
    verify_b6_metadata(&bytes);

    let null_report = Uuid::new_v4();
    let null_body = report_body(
        null_report,
        Uuid::new_v4(),
        None,
        "2027-01-01T12:00:00.123456Z",
    );
    let created = app
        .post_json("/api/reports", &owner, null_body.clone())
        .await;
    assert!(created.status().is_success());
    let tick_response = app
        .put_json(
            &format!("/api/reports/{null_report}/record-tick"),
            &owner,
            serde_json::json!({"recordTick": 42}),
        )
        .await;
    assert!(tick_response.status().is_success());
    let repeated = app.post_json("/api/reports", &owner, null_body).await;
    assert!(repeated.status().is_success());
    assert_eq!(
        repeated.json::<serde_json::Value>().await.unwrap()["recordTick"],
        42
    );
    let stored = PlayerReport::find_by_id(null_report)
        .one(&app.db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.record_tick, Some(42));
    assert_eq!(stored.submitted_at.timestamp_subsec_micros(), 123_456);

    let b6_body = report_body(
        Uuid::parse_str(REPORT_ID).unwrap(),
        Uuid::parse_str(MATCH_ID).unwrap(),
        Some(1),
        "2027-01-01T12:00:00.123456Z",
    );
    let created = app.post_json("/api/reports", &owner, b6_body).await;
    assert!(created.status().is_success());
    let b6_model = PlayerReport::find_by_id(Uuid::parse_str(REPORT_ID).unwrap())
        .one(&app.db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(b6_model.submitted_at.timestamp_subsec_micros(), 123_456);

    let (uploader_id, scoped) = app.create_uploader(&admin, &owner_name).await;
    let processing = app
        .put_json(
            &format!("/api/reports/{REPORT_ID}/archive"),
            &scoped,
            serde_json::json!({"status":"PROCESSING","error":null,"storageKey":null}),
        )
        .await;
    assert!(processing.status().is_success());
    let uploaded = app
        .upload_zip(&scoped, REPORT_ID, MATCH_ID, RECORDING_ID, 1, bytes.clone())
        .await;
    assert_ready(uploaded).await;

    let first = download(&app, &admin.access_token, REPORT_ID).await;
    assert_eq!(first.0, reqwest::StatusCode::OK);
    assert_eq!(first.1, bytes);
    let prefix = format!("reports/{REPORT_ID}/");
    let keys = app.object_keys(&prefix).await;
    assert_eq!(keys.len(), 1);
    assert!(keys[0].contains(&sha256_hex(&bytes)));
    assert_eq!(app.object_bytes(&keys[0]).await, bytes);

    let repeated = app
        .upload_zip(&scoped, REPORT_ID, MATCH_ID, RECORDING_ID, 1, bytes.clone())
        .await;
    assert_ready(repeated).await;
    assert_eq!(
        download(&app, &admin.access_token, REPORT_ID).await.1,
        bytes
    );
    assert_eq!(app.object_keys(&prefix).await.len(), 1);

    assert_eq!(
        app.get_without_auth(&format!("/api/admin/reports/{REPORT_ID}/archive"))
            .await
            .status(),
        reqwest::StatusCode::UNAUTHORIZED
    );
    for token in [&ordinary.access_token, &owner, &scoped] {
        assert_eq!(
            app.get(&format!("/api/admin/reports/{REPORT_ID}/archive"), token)
                .await
                .status(),
            reqwest::StatusCode::FORBIDDEN
        );
    }

    let foreign_name = format!("stage6-foreign-{suffix}");
    let _foreign_owner = app.create_service_token(&admin, &foreign_name).await;
    let (_foreign_id, foreign_scoped) = app.create_uploader(&admin, &foreign_name).await;
    assert_eq!(
        app.upload_zip(
            &foreign_scoped,
            REPORT_ID,
            MATCH_ID,
            RECORDING_ID,
            1,
            bytes.clone()
        )
        .await
        .status(),
        reqwest::StatusCode::FORBIDDEN
    );
    let conflict_recording = Uuid::new_v4().to_string();
    assert_eq!(
        app.upload_zip(
            &scoped,
            REPORT_ID,
            MATCH_ID,
            &conflict_recording,
            1,
            bytes.clone()
        )
        .await
        .status(),
        reqwest::StatusCode::CONFLICT
    );
    assert_eq!(app.object_keys(&prefix).await.len(), 1);
    assert_eq!(
        download(&app, &admin.access_token, REPORT_ID).await.1,
        bytes
    );

    app.delete_object(&keys[0]).await;
    assert_eq!(
        download(&app, &admin.access_token, REPORT_ID).await.0,
        reqwest::StatusCode::NOT_FOUND
    );
    let restored = app
        .upload_zip(&scoped, REPORT_ID, MATCH_ID, RECORDING_ID, 1, bytes.clone())
        .await;
    assert_ready(restored).await;
    assert_eq!(
        download(&app, &admin.access_token, REPORT_ID).await.1,
        bytes
    );
    assert_eq!(app.object_keys(&prefix).await.len(), 1);

    let (rotated_id, rotated) = app.rotate_uploader(&admin, &uploader_id).await;
    assert_eq!(
        app.upload_zip(&scoped, REPORT_ID, MATCH_ID, RECORDING_ID, 1, bytes.clone())
            .await
            .status(),
        reqwest::StatusCode::FORBIDDEN
    );
    let rotated_repeat = app
        .upload_zip(
            &rotated,
            REPORT_ID,
            MATCH_ID,
            RECORDING_ID,
            1,
            bytes.clone(),
        )
        .await;
    assert_ready(rotated_repeat).await;
    app.revoke_uploader(&admin, &rotated_id).await;
    assert_eq!(
        app.upload_zip(
            &rotated,
            REPORT_ID,
            MATCH_ID,
            RECORDING_ID,
            1,
            bytes.clone()
        )
        .await
        .status(),
        reqwest::StatusCode::FORBIDDEN
    );
    assert_eq!(
        download(&app, &admin.access_token, REPORT_ID).await.1,
        bytes
    );

    let (_large_uploader_id, large_scoped) = app.create_uploader(&admin, &owner_name).await;
    run_large_identical_race(&app, &admin, &large_scoped, &owner).await;
    run_large_conflicting_race(&app, &admin, &large_scoped, &owner).await;
    run_lost_response_retry(&app, &admin, &large_scoped, &owner, bytes).await;

    assert!(app.multipart_uploads("reports/").await.is_empty());
}

async fn verify_postgres_types(app: &LiveApp) {
    let row = app
        .db
        .query_one(Statement::from_string(
            DatabaseBackend::Postgres,
            "SELECT COUNT(*)::bigint AS matching FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'player_report' AND ((column_name = 'id' AND data_type = 'uuid') OR (column_name = 'submitted_at' AND data_type = 'timestamp with time zone') OR (column_name = 'archive_size_bytes' AND data_type = 'bigint'))".to_string(),
        ))
        .await
        .unwrap()
        .expect("information_schema row");
    let matching = row.try_get::<i64>("", "matching").unwrap();
    assert_eq!(matching, 3, "real PostgreSQL UUID/timestamptz/bigint types");
}

fn verify_b6_metadata(bytes: &[u8]) {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("B6 ZIP");
    let metadata: serde_json::Value =
        serde_json::from_reader(archive.by_name("metadata.json").expect("B6 metadata"))
            .expect("B6 metadata JSON");
    assert_eq!(metadata["total_ticks"], 70);
    assert_eq!(metadata["chunks"]["c0.flashback"]["duration"], 70);
    assert_eq!(metadata["markers"]["1"]["description"], REPORT_ID);
}

fn report_body(
    report_id: Uuid,
    match_id: Uuid,
    record_tick: Option<i64>,
    submitted_at: &str,
) -> serde_json::Value {
    serde_json::json!({
        "reportId": report_id,
        "matchId": match_id,
        "reporter": {"uuid": REPORTER, "name": "Stage6Reporter", "team": "red"},
        "reported": {"uuid": REPORTED, "name": "Stage6Reported", "team": "blue"},
        "map": "stage6-isolated",
        "mode": "duel",
        "reason": "stage6 synthetic report",
        "submittedAt": submitted_at,
        "recordTick": record_tick,
    })
}

async fn assert_ready(response: reqwest::Response) {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    assert!(status.is_success(), "upload failed {status}: {body}");
    let body: serde_json::Value = serde_json::from_str(&body).expect("upload JSON");
    assert_eq!(body["status"], "READY");
    assert_eq!(body["ready"], true);
}

async fn download(app: &LiveApp, token: &str, report_id: &str) -> (reqwest::StatusCode, Vec<u8>) {
    let response = app
        .get(&format!("/api/admin/reports/{report_id}/archive"), token)
        .await;
    let status = response.status();
    if status != reqwest::StatusCode::OK {
        return (status, Vec::new());
    }
    assert_eq!(
        response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/zip")
    );
    assert_eq!(
        response
            .headers()
            .get(reqwest::header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("private, no-store")
    );
    (
        status,
        response.bytes().await.expect("download bytes").to_vec(),
    )
}

async fn create_large_report(app: &LiveApp, owner: &str, tick: i64) -> (String, String, String) {
    let report_id = Uuid::new_v4().to_string();
    let match_id = Uuid::new_v4().to_string();
    let recording_id = Uuid::new_v4().to_string();
    let body = report_body(
        Uuid::parse_str(&report_id).unwrap(),
        Uuid::parse_str(&match_id).unwrap(),
        Some(tick),
        "2027-01-01T12:00:00.123456Z",
    );
    let response = app.post_json("/api/reports", owner, body).await;
    assert!(response.status().is_success());
    (report_id, match_id, recording_id)
}

async fn run_large_identical_race(
    app: &LiveApp,
    admin: &super::support::IssuedUser,
    scoped: &str,
    owner: &str,
) {
    let (report_id, match_id, recording_id) = create_large_report(app, owner, 70).await;
    let bytes = make_flashback_zip(70, &vec![7_u8; 8 * 1024 * 1024 + 12_345]);
    assert!(bytes.len() > 8 * 1024 * 1024);
    let results = upload_race(
        app,
        scoped,
        &report_id,
        &match_id,
        &recording_id,
        70,
        vec![
            ("a", bytes.clone()),
            ("b", bytes.clone()),
            ("c", bytes.clone()),
        ],
    )
    .await;
    assert!(
        results
            .iter()
            .all(|(_, status)| *status == reqwest::StatusCode::OK),
        "{results:?}"
    );
    let prefix = format!("reports/{report_id}/");
    let keys = app.object_keys(&prefix).await;
    assert_eq!(keys.len(), 1);
    assert!(keys[0].contains(&sha256_hex(&bytes)));
    assert_eq!(app.object_bytes(&keys[0]).await, bytes);
    assert_eq!(
        download(app, &admin.access_token, &report_id).await.1,
        bytes
    );
    assert!(app.multipart_uploads(&prefix).await.is_empty());
}

async fn run_large_conflicting_race(
    app: &LiveApp,
    admin: &super::support::IssuedUser,
    scoped: &str,
    owner: &str,
) {
    let (report_id, match_id, recording_id) = create_large_report(app, owner, 70).await;
    let first = make_flashback_zip(70, &vec![1_u8; 8 * 1024 * 1024 + 1_000]);
    let second = make_flashback_zip(70, &vec![2_u8; 8 * 1024 * 1024 + 2_000]);
    let results = upload_race(
        app,
        scoped,
        &report_id,
        &match_id,
        &recording_id,
        70,
        vec![("first", first.clone()), ("second", second.clone())],
    )
    .await;
    let mut statuses = results
        .iter()
        .map(|(_, status)| status.as_u16())
        .collect::<Vec<_>>();
    statuses.sort_unstable();
    assert_eq!(statuses, vec![200, 409], "{results:?}");
    let winner = if results[0].1 == reqwest::StatusCode::OK {
        first
    } else {
        second
    };
    let prefix = format!("reports/{report_id}/");
    let keys = app.object_keys(&prefix).await;
    assert_eq!(keys.len(), 1);
    assert!(keys[0].contains(&sha256_hex(&winner)));
    assert_eq!(app.object_bytes(&keys[0]).await, winner);
    assert_eq!(
        download(app, &admin.access_token, &report_id).await.1,
        winner
    );
    assert!(app.multipart_uploads(&prefix).await.is_empty());
}

async fn run_lost_response_retry(
    app: &LiveApp,
    admin: &super::support::IssuedUser,
    scoped: &str,
    owner: &str,
    bytes: Vec<u8>,
) {
    let (report_id, match_id, recording_id) = create_large_report(app, owner, 1).await;
    app.drop_next_upload_response
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let lost = app
        .try_upload_zip(
            scoped,
            &report_id,
            &match_id,
            &recording_id,
            1,
            bytes.clone(),
        )
        .await;
    match lost {
        Ok(response) => {
            let _ = response
                .bytes()
                .await
                .expect_err("intentional lost response body");
        }
        Err(_) => {}
    }
    assert_eq!(
        download(app, &admin.access_token, &report_id).await.1,
        bytes
    );
    let retry = app
        .upload_zip(
            scoped,
            &report_id,
            &match_id,
            &recording_id,
            1,
            bytes.clone(),
        )
        .await;
    assert_ready(retry).await;
    assert_eq!(
        download(app, &admin.access_token, &report_id).await.1,
        bytes
    );
    assert_eq!(
        app.object_keys(&format!("reports/{report_id}/"))
            .await
            .len(),
        1
    );
}

async fn upload_race(
    app: &LiveApp,
    token: &str,
    report_id: &str,
    match_id: &str,
    recording_id: &str,
    tick: i64,
    uploads: Vec<(&'static str, Vec<u8>)>,
) -> Vec<(&'static str, reqwest::StatusCode)> {
    let barrier = Arc::new(Barrier::new(uploads.len()));
    let mut tasks = Vec::new();
    for (label, bytes) in uploads {
        let client = app.client.clone();
        let url = app.url(&format!("/api/reports/{report_id}/archive/content"));
        let token = token.to_string();
        let match_id = match_id.to_string();
        let recording_id = recording_id.to_string();
        let barrier = barrier.clone();
        tasks.push(tokio::spawn(async move {
            let sha256 = sha256_hex(&bytes);
            barrier.wait().await;
            let status = client
                .put(url)
                .bearer_auth(token)
                .header(reqwest::header::CONTENT_TYPE, "application/zip")
                .header("X-Match-Id", match_id)
                .header("X-Recording-Id", recording_id)
                .header("X-Record-Tick", tick.to_string())
                .header("X-Archive-Sha256", sha256)
                .body(bytes)
                .send()
                .await
                .expect("race upload")
                .status();
            (label, status)
        }));
    }
    let mut results = Vec::new();
    for task in tasks {
        results.push(task.await.expect("race task"));
    }
    results
}
