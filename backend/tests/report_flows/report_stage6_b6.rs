use std::io::Read as _;

use auth::entities::{PlayerReport, PlayerReportModel};
use reqwest::StatusCode;
use sea_orm::EntityTrait;
use serde_json::{Value, json};
use serial_test::serial;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::common::{IssuedUser, TestApp};

const B6_REPORT_ID: &str = "f350662d-1771-464e-81ef-83c9ad7e0d80";
const B6_MATCH_ID: &str = "89091488-8eb7-426c-b844-5073d12aefed";
const B6_RECORDING_ID: &str = "fae51006-bf1e-4f06-9b17-51fd6e460d0a";
const B6_CONFLICT_RECORDING_ID: &str = "fae51006-bf1e-4f06-9b17-51fd6e460d0b";
const B6_REPORTER_ID: &str = "6f352b7d-52f0-4f3d-9f3d-52d7f0a61001";
const B6_REPORTED_ID: &str = "6f352b7d-52f0-4f3d-9f3d-52d7f0a61002";
const B6_RECORD_TICK: i64 = 1;
const B6_TOTAL_TICKS: u64 = 70;
const B6_FIXTURE_SIZE: usize = 155_686;
const B6_FIXTURE_SHA256: &str = "68939ae1b27f481068a0797367a2b173743f0dba57f8ad32332b2e3fef33dc38";

fn b6_sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn load_b6_fixture() -> Vec<u8> {
    let path = std::env::var_os("SVO_STAGE6_B6_ZIP")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            panic!("SVO_STAGE6_B6_ZIP must name the Stage-6 B6 ZIP when running this ignored test")
        });
    if !path.is_file() {
        panic!(
            "Stage-6 B6 fixture path is absent or not a file: {}. Set SVO_STAGE6_B6_ZIP to the exported f350662d-1771-464e-81ef-83c9ad7e0d80.zip",
            path.display()
        );
    }

    let bytes = std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "Failed to read Stage-6 B6 fixture {}: {error}",
            path.display()
        )
    });
    assert_eq!(
        bytes.len(),
        B6_FIXTURE_SIZE,
        "Unexpected Stage-6 B6 fixture size for {}",
        path.display()
    );
    assert_eq!(
        b6_sha256_hex(&bytes),
        B6_FIXTURE_SHA256,
        "Unexpected Stage-6 B6 fixture SHA-256 for {}",
        path.display()
    );

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.as_slice()))
        .unwrap_or_else(|error| panic!("Stage-6 B6 fixture is not a readable ZIP: {error}"));
    let mut metadata_entry = archive
        .by_name("metadata.json")
        .unwrap_or_else(|error| panic!("Stage-6 B6 fixture has no metadata.json: {error}"));
    let mut metadata_bytes = Vec::new();
    metadata_entry
        .read_to_end(&mut metadata_bytes)
        .expect("read Stage-6 B6 metadata.json");
    let metadata: Value = serde_json::from_slice(&metadata_bytes)
        .expect("Stage-6 B6 metadata.json must contain JSON");
    assert_eq!(
        metadata["total_ticks"].as_u64(),
        Some(B6_TOTAL_TICKS),
        "Stage-6 B6 fixture must contain 70 ticks"
    );
    let marker = metadata["markers"]
        .get("1")
        .expect("Stage-6 B6 fixture must contain marker tick 1");
    assert_eq!(
        marker["description"].as_str(),
        Some(B6_REPORT_ID),
        "Stage-6 B6 marker 1 must describe the README reportId"
    );
    drop(metadata_entry);
    drop(archive);

    bytes
}

fn b6_report_body() -> Value {
    json!({
        "reportId": B6_REPORT_ID,
        "matchId": B6_MATCH_ID,
        "reporter": {
            "uuid": B6_REPORTER_ID,
            "name": "Stage6B6Reporter",
            "team": "red"
        },
        "reported": {
            "uuid": B6_REPORTED_ID,
            "name": "Stage6B6Reported",
            "team": "blue"
        },
        "map": "stage6-b6-mock-arena",
        "mode": "stage6-b6-mock-mode",
        "reason": "Stage 6 B6 mock-backed handler integration",
        "submittedAt": "2027-01-01T12:00:00Z",
        "recordTick": B6_RECORD_TICK
    })
}

async fn b6_success_json(response: reqwest::Response, context: &str) -> Value {
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        panic!("{context}: expected success, got HTTP {status}: {body}");
    }
    response
        .json()
        .await
        .unwrap_or_else(|error| panic!("{context}: invalid success JSON: {error}"))
}

async fn assert_b6_status(response: reqwest::Response, expected: StatusCode, context: &str) {
    let actual = response.status();
    if actual != expected {
        let body = response.text().await.unwrap_or_default();
        panic!("{context}: expected HTTP {expected}, got {actual}: {body}");
    }
}

async fn create_b6_report(app: &TestApp, owner_token: &str) {
    let created = b6_success_json(
        app.post_json("/api/reports", owner_token, b6_report_body())
            .await,
        "create Stage-6 B6 owner report",
    )
    .await;
    assert_eq!(created["id"], B6_REPORT_ID);
    assert_eq!(created["matchId"], B6_MATCH_ID);
    assert_eq!(created["recordTick"], B6_RECORD_TICK);
    assert_eq!(created["archiveStatus"], "PENDING");
}

async fn issue_b6_uploader(
    app: &TestApp,
    admin: &IssuedUser,
    owner_system_name: &str,
) -> (String, String) {
    let body = b6_success_json(
        app.post_json(
            "/api/admin/report-archive-uploaders",
            &admin.access_token,
            json!({
                "ownerSystemName": owner_system_name,
                "description": "Stage-6 B6 isolated mock uploader"
            }),
        )
        .await,
        "issue Stage-6 B6 scoped uploader as human superuser",
    )
    .await;
    let id = body["id"]
        .as_str()
        .expect("Stage-6 B6 uploader ID")
        .to_string();
    let token = body["plaintextToken"]
        .as_str()
        .expect("Stage-6 B6 uploader plaintext token")
        .to_string();
    assert!(token.starts_with("svca_"));
    (id, token)
}

async fn rotate_b6_uploader(
    app: &TestApp,
    admin: &IssuedUser,
    uploader_id: &str,
) -> (String, String) {
    let body = b6_success_json(
        app.post_json(
            &format!("/api/admin/report-archive-uploaders/{uploader_id}/rotate"),
            &admin.access_token,
            json!({"reason": "Stage-6 B6 mock rotation"}),
        )
        .await,
        "rotate Stage-6 B6 scoped uploader",
    )
    .await;
    let id = body["id"]
        .as_str()
        .expect("rotated Stage-6 B6 uploader ID")
        .to_string();
    let token = body["plaintextToken"]
        .as_str()
        .expect("rotated Stage-6 B6 plaintext token")
        .to_string();
    assert!(token.starts_with("svca_"));
    (id, token)
}

async fn put_b6_archive(
    app: &TestApp,
    token: &str,
    report_id: &str,
    recording_id: &str,
    bytes: &[u8],
    sha256: &str,
) -> reqwest::Response {
    let url = app.url(&format!("/api/reports/{report_id}/archive/content"));
    let token = token.to_string();
    let recording_id = recording_id.to_string();
    let sha256 = sha256.to_string();
    let bytes = bytes.to_vec();
    let content_length = bytes.len();
    app.send_with_retry(|| {
        app.client
            .put(&url)
            .bearer_auth(&token)
            .header(reqwest::header::CONTENT_TYPE, "application/zip")
            .header(reqwest::header::CONTENT_LENGTH, content_length.to_string())
            .header("X-Match-Id", B6_MATCH_ID)
            .header("X-Recording-Id", &recording_id)
            .header("X-Record-Tick", B6_RECORD_TICK.to_string())
            .header("X-Archive-Sha256", &sha256)
            .body(bytes.clone())
    })
    .await
}

async fn put_b6_fixture(
    app: &TestApp,
    token: &str,
    recording_id: &str,
    fixture: &[u8],
) -> reqwest::Response {
    put_b6_archive(
        app,
        token,
        B6_REPORT_ID,
        recording_id,
        fixture,
        B6_FIXTURE_SHA256,
    )
    .await
}

async fn assert_b6_ready(response: reqwest::Response, context: &str) {
    let body = b6_success_json(response, context).await;
    assert_eq!(body["status"], "READY", "{context}");
    assert_eq!(body["ready"].as_bool(), Some(true), "{context}");
    assert!(
        body.get("storageKey").is_none(),
        "{context} leaked a storage key"
    );
}

async fn assert_b6_download(app: &TestApp, admin_token: &str, expected: &[u8]) {
    let response = app
        .get_json(
            &format!("/api/admin/reports/{B6_REPORT_ID}/archive"),
            admin_token,
        )
        .await;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        panic!("Stage-6 B6 superuser download failed: HTTP {status}: {body}");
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
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok()),
        Some(expected.len().to_string().as_str())
    );
    assert_eq!(
        response
            .headers()
            .get(reqwest::header::CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok()),
        Some(format!("attachment; filename=\"report-{B6_REPORT_ID}.zip\"").as_str())
    );
    assert_eq!(
        response
            .headers()
            .get(reqwest::header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("private, no-store")
    );
    let downloaded = response.bytes().await.expect("Stage-6 B6 downloaded bytes");
    assert_eq!(downloaded.len(), B6_FIXTURE_SIZE);
    assert_eq!(b6_sha256_hex(&downloaded), B6_FIXTURE_SHA256);
    assert_eq!(
        downloaded.as_ref(),
        expected,
        "Stage-6 B6 download differs from the runtime fixture"
    );
}

async fn b6_report_model(app: &TestApp) -> PlayerReportModel {
    PlayerReport::find_by_id(Uuid::parse_str(B6_REPORT_ID).expect("Stage-6 B6 report UUID"))
        .one(&app.db)
        .await
        .expect("load Stage-6 B6 report")
        .expect("Stage-6 B6 report exists")
}

async fn assert_b6_winner(app: &TestApp, expected_key: &str) {
    let stored = b6_report_model(app).await;
    assert_eq!(
        stored.recording_id,
        Some(Uuid::parse_str(B6_RECORDING_ID).expect("Stage-6 B6 recording UUID"))
    );
    assert_eq!(stored.archive_sha256.as_deref(), Some(B6_FIXTURE_SHA256));
    assert_eq!(stored.archive_size_bytes, Some(B6_FIXTURE_SIZE as i64));
    assert_eq!(stored.archive_s3_key.as_deref(), Some(expected_key));
    assert!(stored.archive_confirmed_at.is_some());
    assert_eq!(
        app.s3_keys().await.len(),
        1,
        "Stage-6 B6 winner must remain the only mock-S3 object"
    );
}

#[tokio::test]
#[serial]
#[ignore = "requires SVO_STAGE6_B6_ZIP runtime fixture"]
async fn stage6_b6_real_fixture_through_mock_backed_app_apis() {
    let fixture = load_b6_fixture();
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("Stage6B6Admin", true, &[]).await;
    let ordinary_user = app
        .issue_user_token("Stage6B6OrdinaryUser", false, &[])
        .await;

    let run_id = Uuid::new_v4().simple().to_string();
    let owner_name = format!("stage6-b6-owner-{}", &run_id[..12]);
    let foreign_owner_name = format!("stage6-b6-foreign-{}", &run_id[..12]);
    let owner_service = app.create_service_token(&admin, &owner_name).await;
    let foreign_service = app.create_service_token(&admin, &foreign_owner_name).await;
    create_b6_report(&app, &owner_service).await;

    let (uploader_id, scoped_token) = issue_b6_uploader(&app, &admin, &owner_name).await;
    let (_, foreign_scoped_token) = issue_b6_uploader(&app, &admin, &foreign_owner_name).await;

    let foreign_processing = app
        .put_json(
            &format!("/api/reports/{B6_REPORT_ID}/archive"),
            &foreign_scoped_token,
            json!({"status": "PROCESSING", "error": null, "storageKey": null}),
        )
        .await;
    assert_b6_status(
        foreign_processing,
        StatusCode::FORBIDDEN,
        "foreign scoped owner cannot send PROCESSING",
    )
    .await;
    let foreign_scoped_upload =
        put_b6_fixture(&app, &foreign_scoped_token, B6_RECORDING_ID, &fixture).await;
    assert_b6_status(
        foreign_scoped_upload,
        StatusCode::FORBIDDEN,
        "foreign scoped owner cannot upload",
    )
    .await;
    let foreign_service_upload =
        put_b6_fixture(&app, &foreign_service, B6_RECORDING_ID, &fixture).await;
    assert_b6_status(
        foreign_service_upload,
        StatusCode::FORBIDDEN,
        "foreign ordinary service owner cannot upload",
    )
    .await;
    assert!(app.s3_keys().await.is_empty());

    let processing = b6_success_json(
        app.put_json(
            &format!("/api/reports/{B6_REPORT_ID}/archive"),
            &scoped_token,
            json!({"status": "PROCESSING", "error": null, "storageKey": null}),
        )
        .await,
        "send Stage-6 B6 PROCESSING with scoped token",
    )
    .await;
    assert_eq!(processing["status"], "PROCESSING");
    assert_eq!(processing["ready"].as_bool(), Some(false));

    let first_upload = put_b6_fixture(&app, &scoped_token, B6_RECORDING_ID, &fixture).await;
    assert_b6_ready(first_upload, "first Stage-6 B6 ZIP upload").await;
    assert_b6_download(&app, &admin.access_token, &fixture).await;
    assert_eq!(app.s3_keys().await.len(), 1);
    assert_eq!(app.s3_stats().await["putAttempts"], 1);
    let key = b6_report_model(&app)
        .await
        .archive_s3_key
        .expect("Stage-6 B6 archive key");

    let repeated_upload = put_b6_fixture(&app, &scoped_token, B6_RECORDING_ID, &fixture).await;
    assert_b6_ready(repeated_upload, "identical Stage-6 B6 ZIP repeat").await;
    assert_b6_download(&app, &admin.access_token, &fixture).await;
    assert_eq!(app.s3_keys().await.len(), 1);
    assert_eq!(app.s3_stats().await["putAttempts"], 1);

    let download_path = format!("/api/admin/reports/{B6_REPORT_ID}/archive");
    let guest = app.get_without_auth(&download_path).await;
    assert_b6_status(
        guest,
        StatusCode::UNAUTHORIZED,
        "guest admin download denial",
    )
    .await;
    let ordinary = app
        .get_json(&download_path, &ordinary_user.access_token)
        .await;
    assert_b6_status(
        ordinary,
        StatusCode::FORBIDDEN,
        "ordinary user admin download denial",
    )
    .await;
    let ordinary_service = app.get_json(&download_path, &owner_service).await;
    assert_b6_status(
        ordinary_service,
        StatusCode::FORBIDDEN,
        "ordinary service admin download denial",
    )
    .await;
    let scoped_admin = app.get_json(&download_path, &scoped_token).await;
    assert_b6_status(
        scoped_admin,
        StatusCode::FORBIDDEN,
        "scoped token admin download denial",
    )
    .await;

    let recording_conflict =
        put_b6_fixture(&app, &scoped_token, B6_CONFLICT_RECORDING_ID, &fixture).await;
    assert_b6_status(
        recording_conflict,
        StatusCode::CONFLICT,
        "conflicting recordingId",
    )
    .await;
    assert_b6_winner(&app, &key).await;
    assert_b6_download(&app, &admin.access_token, &fixture).await;

    let mut conflicting_content = fixture.clone();
    conflicting_content[0] ^= 0xFF;
    let conflicting_hash = b6_sha256_hex(&conflicting_content);
    assert_ne!(conflicting_hash, B6_FIXTURE_SHA256);
    let content_conflict = put_b6_archive(
        &app,
        &scoped_token,
        B6_REPORT_ID,
        B6_RECORDING_ID,
        &conflicting_content,
        &conflicting_hash,
    )
    .await;
    assert_b6_status(
        content_conflict,
        StatusCode::CONFLICT,
        "conflicting archive content",
    )
    .await;
    assert_b6_winner(&app, &key).await;
    assert_b6_download(&app, &admin.access_token, &fixture).await;

    app.delete_s3_object(&key).await;
    assert!(app.s3_keys().await.is_empty());
    let missing = app.get_json(&download_path, &admin.access_token).await;
    assert_b6_status(
        missing,
        StatusCode::NOT_FOUND,
        "missing confirmed Stage-6 B6 object",
    )
    .await;
    let restored = put_b6_fixture(&app, &scoped_token, B6_RECORDING_ID, &fixture).await;
    assert_b6_ready(restored, "identical Stage-6 B6 missing-object restore").await;
    assert_b6_download(&app, &admin.access_token, &fixture).await;
    assert_b6_winner(&app, &key).await;
    assert_eq!(app.s3_stats().await["putAttempts"], 2);

    let (rotated_id, rotated_token) = rotate_b6_uploader(&app, &admin, &uploader_id).await;
    assert_ne!(rotated_id, uploader_id);
    assert_ne!(rotated_token, scoped_token);
    let old_after_rotation = put_b6_fixture(&app, &scoped_token, B6_RECORDING_ID, &fixture).await;
    assert_b6_status(
        old_after_rotation,
        StatusCode::FORBIDDEN,
        "old scoped token after rotation",
    )
    .await;
    let new_after_rotation = put_b6_fixture(&app, &rotated_token, B6_RECORDING_ID, &fixture).await;
    assert_b6_ready(new_after_rotation, "new scoped token after rotation").await;
    assert_b6_download(&app, &admin.access_token, &fixture).await;
    assert_b6_winner(&app, &key).await;

    let revoked = app
        .post_json(
            &format!("/api/admin/report-archive-uploaders/{rotated_id}/revoke"),
            &admin.access_token,
            json!({"reason": "Stage-6 B6 mock revoke"}),
        )
        .await;
    assert_b6_status(revoked, StatusCode::OK, "revoke rotated scoped token").await;
    let after_revoke = put_b6_fixture(&app, &rotated_token, B6_RECORDING_ID, &fixture).await;
    assert_b6_status(after_revoke, StatusCode::FORBIDDEN, "revoked scoped token").await;
    assert_b6_download(&app, &admin.access_token, &fixture).await;
    assert_b6_winner(&app, &key).await;
    assert_eq!(app.s3_stats().await["putAttempts"], 2);
}
