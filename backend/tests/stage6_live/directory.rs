use auth::entities::{
    LittlemiceCheck, LittlemiceCheckActiveModel, PlayerReport, PlayerReportActiveModel,
};
use aws_sdk_s3::primitives::ByteStream;
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
use serial_test::serial;
use uuid::Uuid;

use super::support::{
    BROWSER_PNG_FILES, LiveApp, load_b6_fixture, load_browser_png, sha256_hex, upload_browser_png,
};

const COUNT: usize = 35;

#[tokio::test]
#[ignore = "requires isolated loopback PostgreSQL and RustFS"]
#[serial]
async fn real_postgres_directory_filters_and_navigation() {
    let app = LiveApp::spawn(None).await;
    let admin = app.issue_user_token("Stage6DirectoryAdmin", true).await;
    let ordinary = app.issue_user_token("Stage6DirectoryUser", false).await;
    let suffix = Uuid::new_v4().simple().to_string()[..8].to_string();
    let owner_name = format!("stage6-directory-{suffix}");
    let owner = app.create_service_token(&admin, &owner_name).await;
    let mut screenshot_index = 0_usize;
    let mut uploaded_pngs = Vec::new();

    for index in 0..COUNT {
        let reporter = participant_id(index, 2);
        let reported = participant_id(index, 3);
        let body = serde_json::json!({
            "reportId": report_id(index),
            "matchId": participant_id(index, 1),
            "reporter": {"uuid": reporter, "name": format!("LiveReporter{index:02}"), "team": "red"},
            "reported": {"uuid": reported, "name": format!("LiveReported{index:02}"), "team": "blue"},
            "map": "stage6-directory",
            "mode": "duel",
            "reason": "stage6 directory filter",
            "submittedAt": submitted_at(index).to_rfc3339_opts(SecondsFormat::Micros, true),
            "recordTick": index as i64,
        });
        let response = app.post_json("/api/reports", &owner, body).await;
        assert!(response.status().is_success(), "create report {index}");

        for role in ["reporter", "reported"] {
            let ready = (20..=23).contains(&index) || (index == 24 && role == "reporter");
            if !ready {
                continue;
            }
            let player = if role == "reporter" {
                reporter
            } else {
                reported
            };
            let check = app
                .post_json(
                    "/api/littlemice/checks",
                    &owner,
                    serde_json::json!({"playerUuid": player}),
                )
                .await;
            assert!(check.status().is_success());
            let check: serde_json::Value = check.json().await.unwrap();
            let check_id = check["id"].as_str().unwrap();
            let delivery = app
                .put_json(
                    &format!("/api/reports/{}/checks/{role}/delivery", report_id(index)),
                    &owner,
                    serde_json::json!({"status":"ACCEPTED","checkId":check_id,"failureReason":null}),
                )
                .await;
            assert!(delivery.status().is_success());
            let (file_name, crop) = BROWSER_PNG_FILES[screenshot_index];
            screenshot_index += 1;
            let png = load_browser_png(file_name, crop);
            let key = format!("private/stage6/{check_id}.png");
            upload_browser_png(&app, &key, png.clone()).await;
            uploaded_pngs.push((check_id.to_string(), png.clone()));

            let model = LittlemiceCheck::find_by_id(Uuid::parse_str(check_id).unwrap())
                .one(&app.db)
                .await
                .unwrap()
                .unwrap();
            let mut active: LittlemiceCheckActiveModel = model.into();
            let now = Utc::now();
            active.status = Set("passed".to_string());
            active.push_token_hash = Set(None);
            active.received_at = Set(Some(now));
            active.completed_at = Set(Some(now));
            active.screenshot_s3_key = Set(Some(key));
            active.screenshot_content_type = Set(Some("image/png".to_string()));
            active.screenshot_size_bytes = Set(Some(png.len() as i64));
            active.updated_at = Set(now);
            active.update(&app.db).await.unwrap();
        }
    }

    assert_eq!(screenshot_index, 9);
    assert_eq!(uploaded_pngs.len(), 9);
    for (check_id, expected) in uploaded_pngs {
        let path = format!("/api/admin/littlemice/checks/{check_id}/screenshot");
        let response = app.get(&path, &admin.access_token).await;
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{check_id}");
        assert_eq!(
            response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("image/png")
        );
        let bytes = response.bytes().await.expect("authorized PNG bytes");
        assert_eq!(bytes.as_ref(), expected.as_slice(), "{check_id}");
        image::load_from_memory(&bytes).expect("authorized PNG must decode");
        let forbidden = app.get(&path, &ordinary.access_token).await;
        assert_eq!(forbidden.status(), reqwest::StatusCode::FORBIDDEN);
    }

    let archive_bytes = load_b6_fixture();
    for index in [8, 9] {
        let model = PlayerReport::find_by_id(report_id(index))
            .one(&app.db)
            .await
            .unwrap()
            .unwrap();
        let mut active: PlayerReportActiveModel = model.into();
        if index == 8 {
            let key = format!("private/stage6/{index}.zip");
            app.s3
                .put_object()
                .bucket(&app.config.s3.bucket)
                .key(&key)
                .content_type("application/zip")
                .body(ByteStream::from(archive_bytes.clone()))
                .send()
                .await
                .expect("upload confirmed browser ZIP");
            assert_eq!(app.object_bytes(&key).await, archive_bytes);
            active.archive_status = Set("READY".to_string());
            active.recording_id = Set(Some(Uuid::new_v4()));
            active.archive_s3_key = Set(Some(key));
            active.archive_sha256 = Set(Some(sha256_hex(&archive_bytes)));
            active.archive_size_bytes = Set(Some(archive_bytes.len() as i64));
            active.archive_confirmed_at = Set(Some(Utc::now()));
        } else {
            active.archive_status = Set("PENDING".to_string());
            active.recording_id = Set(None);
            active.archive_s3_key = Set(None);
            active.archive_sha256 = Set(None);
            active.archive_size_bytes = Set(None);
            active.archive_confirmed_at = Set(None);
        }
        active.update(&app.db).await.unwrap();
    }

    let negative_id = report_id(99);
    let negative = app
        .post_json(
            "/api/reports",
            &owner,
            serde_json::json!({
                "reportId": negative_id,
                "matchId": participant_id(99, 1),
                "reporter": {"uuid": participant_id(99, 2), "name": "NegativeMissingReporter", "team": "red"},
                "reported": {"uuid": participant_id(99, 3), "name": "NegativeMissingReported", "team": "blue"},
                "map": "stage6-negative",
                "mode": "duel",
                "reason": "negative-only confirmed archive with missing object",
                "submittedAt": submitted_at(99).to_rfc3339_opts(SecondsFormat::Micros, true),
                "recordTick": 99,
            }),
        )
        .await;
    assert!(negative.status().is_success());
    let negative_model = PlayerReport::find_by_id(negative_id)
        .one(&app.db)
        .await
        .unwrap()
        .unwrap();
    let mut negative_active: PlayerReportActiveModel = negative_model.into();
    negative_active.archive_status = Set("READY".to_string());
    negative_active.recording_id = Set(Some(Uuid::new_v4()));
    negative_active.archive_s3_key = Set(Some("private/stage6/negative-missing.zip".to_string()));
    negative_active.archive_sha256 = Set(Some(sha256_hex(&archive_bytes)));
    negative_active.archive_size_bytes = Set(Some(archive_bytes.len() as i64));
    negative_active.archive_confirmed_at = Set(Some(Utc::now()));
    negative_active.update(&app.db).await.unwrap();

    let confirmed_download = app
        .get(
            &format!("/api/admin/reports/{}/archive", report_id(8)),
            &admin.access_token,
        )
        .await;
    assert_eq!(confirmed_download.status(), reqwest::StatusCode::OK);
    assert_eq!(
        confirmed_download
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/zip")
    );
    assert_eq!(
        confirmed_download
            .bytes()
            .await
            .expect("confirmed ZIP bytes"),
        archive_bytes
    );
    let confirmed_forbidden = app
        .get(
            &format!("/api/admin/reports/{}/archive", report_id(8)),
            &ordinary.access_token,
        )
        .await;
    assert_eq!(confirmed_forbidden.status(), reqwest::StatusCode::FORBIDDEN);
    let negative_download = app
        .get(
            &format!("/api/admin/reports/{negative_id}/archive"),
            &admin.access_token,
        )
        .await;
    assert_eq!(negative_download.status(), reqwest::StatusCode::NOT_FOUND);
    let negative_forbidden = app
        .get(
            &format!("/api/admin/reports/{negative_id}/archive"),
            &ordinary.access_token,
        )
        .await;
    assert_eq!(negative_forbidden.status(), reqwest::StatusCode::FORBIDDEN);

    let all = list(&app, &admin.access_token, "perPage=100&sort=asc").await;
    assert_eq!(all["total"], COUNT);
    assert_eq!(
        ids(&all),
        (0..COUNT)
            .map(report_id)
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
    );
    let descending = list(&app, &admin.access_token, "perPage=100&sort=desc").await;
    assert_eq!(
        ids(&descending),
        (0..COUNT)
            .rev()
            .map(report_id)
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
    );

    let prefix = report_id(0).to_string()[..8].to_string();
    let by_prefix = list(&app, &admin.access_token, &format!("q={prefix}")).await;
    assert_eq!(by_prefix["total"], 1);
    assert_eq!(ids(&by_prefix), vec![report_id(0).to_string()]);
    let by_name = list(&app, &admin.access_token, "q=lIvErEpOrTeR07").await;
    assert_eq!(by_name["total"], 1);
    assert_eq!(ids(&by_name), vec![report_id(7).to_string()]);

    let ready = list(
        &app,
        &admin.access_token,
        "materials=ready&sort=asc&perPage=100",
    )
    .await;
    assert_eq!(
        ids(&ready),
        (20..=23)
            .map(report_id)
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
    );
    let partial = list(
        &app,
        &admin.access_token,
        "materials=partial&sort=asc&perPage=100",
    )
    .await;
    assert_eq!(ids(&partial), vec![report_id(24).to_string()]);
    let unavailable = list(
        &app,
        &admin.access_token,
        "materials=unavailable&perPage=100",
    )
    .await;
    assert_eq!(unavailable["total"], 30);

    let archive_ready = list(&app, &admin.access_token, "archiveStatus=READY&perPage=100").await;
    assert_eq!(ids(&archive_ready), vec![report_id(8).to_string()]);
    let all_archives = list(&app, &admin.access_token, "perPage=100&sort=asc").await;
    let confirmed = item(&all_archives, 8);
    assert_eq!(confirmed["archive"]["status"], "READY");
    assert_eq!(confirmed["archive"]["ready"], true);
    assert_eq!(confirmed["archive"]["sizeBytes"], 155_686);
    let pending = item(&all_archives, 9);
    assert_eq!(pending["archive"]["status"], "PENDING");
    assert_eq!(pending["archive"]["ready"], false);
    assert!(pending["archive"]["sizeBytes"].is_null());
    let negative = list(&app, &admin.access_token, "q=NegativeMissing").await;
    assert_eq!(negative["total"], 1);
    assert_eq!(negative["items"][0]["archive"]["ready"], true);
    let serialized = serde_json::to_string(&all_archives).unwrap();
    assert!(!serialized.contains("private/stage6"));
    assert!(!serialized.contains("archiveS3Key"));
    assert!(!serialized.contains("storageKey"));

    let combined = list(
        &app,
        &admin.access_token,
        "q=Live&materials=ready&archiveStatus=PENDING&sort=asc&page=2&perPage=2",
    )
    .await;
    assert_eq!(combined["total"], 4);
    assert_eq!(combined["totalPages"], 2);
    assert_eq!(
        ids(&combined),
        vec![report_id(22).to_string(), report_id(23).to_string()]
    );
    let period = list(
        &app,
        &admin.access_token,
        &format!(
            "from={}&to={}&sort=asc&perPage=100",
            date_param(10),
            date_param(12)
        ),
    )
    .await;
    assert_eq!(
        ids(&period),
        vec![report_id(10).to_string(), report_id(11).to_string()]
    );

    assert_navigation(&app, &admin.access_token, 10, "sort=asc", Some(9), Some(11)).await;
    assert_navigation(
        &app,
        &admin.access_token,
        10,
        "sort=desc",
        Some(11),
        Some(9),
    )
    .await;
    assert_navigation(
        &app,
        &admin.access_token,
        21,
        "materials=ready&sort=asc",
        Some(20),
        Some(22),
    )
    .await;
    assert_navigation(
        &app,
        &admin.access_token,
        0,
        "materials=ready&sort=asc",
        None,
        None,
    )
    .await;
}

fn report_id(index: usize) -> Uuid {
    Uuid::parse_str(&format!("{index:08x}-6000-4000-8000-1a2b3c4d5e6f")).unwrap()
}

fn participant_id(index: usize, family: u8) -> Uuid {
    Uuid::parse_str(&format!(
        "{index:08x}-6{family:02x}0-4000-8000-1a2b3c4d5e6f"
    ))
    .unwrap()
}

fn submitted_at(index: usize) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2027-01-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
        + Duration::minutes((index / 2) as i64)
}

fn date_param(index: usize) -> String {
    submitted_at(index).to_rfc3339_opts(SecondsFormat::Secs, true)
}

async fn list(app: &LiveApp, token: &str, query: &str) -> serde_json::Value {
    let query = isolated_query(query);
    let response = app.get(&format!("/api/admin/reports?{query}"), token).await;
    assert!(
        response.status().is_success(),
        "list {query}: {}",
        response.text().await.unwrap_or_default()
    );
    response.json().await.unwrap()
}

fn isolated_query(query: &str) -> String {
    if query.split('&').any(|part| part.starts_with("q=")) {
        query.to_string()
    } else {
        format!("q=Live&{query}")
    }
}

fn ids(body: &serde_json::Value) -> Vec<String> {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_string())
        .collect()
}

fn item(body: &serde_json::Value, index: usize) -> &serde_json::Value {
    let id = report_id(index).to_string();
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"].as_str() == Some(id.as_str()))
        .unwrap()
}

async fn assert_navigation(
    app: &LiveApp,
    token: &str,
    index: usize,
    query: &str,
    previous: Option<usize>,
    next: Option<usize>,
) {
    let query = isolated_query(query);
    let response = app
        .get(
            &format!("/api/admin/reports/{}/navigation?{query}", report_id(index)),
            token,
        )
        .await;
    assert!(response.status().is_success());
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(
        body["previousId"].as_str(),
        previous
            .map(|index| report_id(index).to_string())
            .as_deref()
    );
    assert_eq!(
        body["nextId"].as_str(),
        next.map(|index| report_id(index).to_string()).as_deref()
    );
}
