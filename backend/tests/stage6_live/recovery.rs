use auth::app::config::DatabaseConfig;
use auth::entities::PlayerReport;
use auth::services::db::connect_db;
use chrono::{DateTime, SecondsFormat, Utc};
use sea_orm::{ConnectionTrait, DatabaseBackend, EntityTrait, Statement};
use serial_test::serial;
use uuid::Uuid;

use super::support::{
    IssuedUser, LiveApp, load_b6_fixture, load_browser_png, required_env, sha256_hex,
};

const REPORTER: &str = "50000000-0000-4000-8000-000000000001";
const REPORTED: &str = "50000000-0000-4000-8000-000000000002";

#[tokio::test]
#[ignore = "requires a unique one-off PostgreSQL database and isolated RustFS"]
#[serial]
async fn real_lm_expiry_and_idempotent_archive_retry() {
    let (database_name, database_url) = create_recovery_database().await;
    let app = LiveApp::spawn_with_recovery_options(None, database_url, 2, 1).await;
    let output = required_env("SVO_STAGE6_RECOVERY_OUTPUT");
    let admin = app.issue_user_token("Stage6RecoveryAdmin", true).await;
    let ordinary = app.issue_user_token("Stage6RecoveryUser", false).await;
    let suffix = Uuid::new_v4().simple().to_string()[..8].to_string();
    let owner_name = format!("stage6-recovery-{suffix}");
    let owner = app.create_service_token(&admin, &owner_name).await;
    let (_uploader_id, scoped) = app.create_uploader(&admin, &owner_name).await;

    let report_id = Uuid::new_v4();
    let match_id = Uuid::new_v4();
    let recording_id = Uuid::new_v4();
    let created = app
        .post_json(
            "/api/reports",
            &owner,
            serde_json::json!({
                "reportId": report_id,
                "matchId": match_id,
                "reporter": {"uuid": REPORTER, "name": "RecoveryReporter", "team": "red"},
                "reported": {"uuid": REPORTED, "name": "RecoveryReported", "team": "blue"},
                "map": "stage6-recovery",
                "mode": "duel",
                "reason": "real expiry worker and idempotent retry",
                "submittedAt": Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true),
                "recordTick": 1,
            }),
        )
        .await;
    assert!(created.status().is_success());

    let reporter_check = create_lm_check(&app, &owner, REPORTER).await;
    let reporter_id = reporter_check["id"].as_str().unwrap().to_string();
    deliver(&app, &owner, report_id, "reporter", &reporter_id).await;
    let png = load_browser_png("s6b-b6-first.png", None);
    push_png(&app, &reporter_check, "s6b-b6-first.png", png.clone()).await;

    let reported_created_at = Utc::now();
    let reported_check = create_lm_check(&app, &owner, REPORTED).await;
    let reported_id = reported_check["id"].as_str().unwrap().to_string();
    let expires_at = DateTime::parse_from_rfc3339(
        reported_check["expiresAt"]
            .as_str()
            .expect("reported expiry"),
    )
    .expect("reported expiry RFC3339")
    .with_timezone(&Utc);
    deliver(&app, &owner, report_id, "reported", &reported_id).await;

    let archive_bytes = load_b6_fixture();
    let processing = app
        .put_json(
            &format!("/api/reports/{report_id}/archive"),
            &scoped,
            serde_json::json!({"status":"PROCESSING","error":null,"storageKey":null}),
        )
        .await;
    assert!(processing.status().is_success());
    let uploaded = app
        .upload_zip(
            &scoped,
            &report_id.to_string(),
            &match_id.to_string(),
            &recording_id.to_string(),
            1,
            archive_bytes.clone(),
        )
        .await;
    assert_ready(uploaded).await;
    let ready_before = PlayerReport::find_by_id(report_id)
        .one(&app.db)
        .await
        .unwrap()
        .unwrap();

    let initial = detail(&app, &admin, report_id).await;
    assert_eq!(role_check(&initial, "reporter")["materialsStatus"], "READY");
    assert_eq!(
        role_check(&initial, "reported")["littlemiceStatus"],
        "pending"
    );

    let (expired_detail, observed_at) = wait_for_expiry(&app, &admin, report_id).await;
    let expiry_delay_ms = (observed_at - expires_at).num_milliseconds();
    assert!(
        expiry_delay_ms >= 0,
        "expiry observed before push TTL deadline"
    );
    assert!(
        (observed_at - reported_created_at).num_milliseconds() >= 2_000,
        "worker did not wait for the configured two-second TTL"
    );
    assert!(expiry_delay_ms < 15_000, "expiry worker took too long");

    let reporter = role_check(&expired_detail, "reporter");
    assert_eq!(reporter["deliveryStatus"], "ACCEPTED");
    assert_eq!(reporter["materialsStatus"], "READY");
    assert_eq!(reporter["littlemiceStatus"], "passed");
    assert!(reporter["screenshotUrl"].as_str().is_some());
    let reported = role_check(&expired_detail, "reported");
    assert_eq!(reported["deliveryStatus"], "ACCEPTED");
    assert_eq!(reported["materialsStatus"], "FAILED");
    assert_eq!(reported["littlemiceStatus"], "failed_timeout");
    assert_eq!(reported["materialsError"], "push_timeout");
    assert!(reported["screenshotUrl"].is_null());
    assert!(reported["screenshot2Url"].is_null());
    assert!(reported["logUrl"].is_null());
    if let Some(url) = reported["littlemiceUrl"].as_str() {
        assert!(url.ends_with(&reported_id), "foreign LM link: {url}");
    }

    let lm_detail = app
        .get(&format!("/api/littlemice/checks/{reported_id}"), &owner)
        .await;
    assert!(lm_detail.status().is_success());
    let lm_detail: serde_json::Value = lm_detail.json().await.unwrap();
    assert_eq!(lm_detail["status"], "failed_timeout");
    assert_eq!(lm_detail["failureReason"], "push_timeout");
    assert!(lm_detail["completedAt"].is_string());

    let list = app
        .get(
            &format!("/api/admin/reports?q={report_id}&perPage=5"),
            &admin.access_token,
        )
        .await;
    assert!(list.status().is_success());
    let list: serde_json::Value = list.json().await.unwrap();
    assert_eq!(list["total"], 1);
    let list_reporter = role_check(&list["items"][0], "reporter");
    let list_reported = role_check(&list["items"][0], "reported");
    assert_eq!(list_reporter["materialsStatus"], "READY");
    assert_eq!(list_reporter["littlemiceStatus"], "passed");
    assert_eq!(list_reported["materialsStatus"], "FAILED");
    assert_eq!(list_reported["littlemiceStatus"], "failed_timeout");
    assert!(list_reported.get("checkId").is_none());

    expect_forbidden(&app, &ordinary, report_id).await;
    let png_path = format!("/api/admin/littlemice/checks/{reporter_id}/screenshot");
    let png_response = app.get(&png_path, &admin.access_token).await;
    assert_eq!(png_response.status(), reqwest::StatusCode::OK);
    assert_eq!(
        png_response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/png")
    );
    let downloaded_png = png_response.bytes().await.unwrap();
    assert_eq!(downloaded_png.as_ref(), png.as_slice());
    image::load_from_memory(&downloaded_png).expect("successful-side PNG decode");
    assert_eq!(
        app.get(&png_path, &ordinary.access_token).await.status(),
        reqwest::StatusCode::FORBIDDEN
    );
    let missing_png_path = format!("/api/admin/littlemice/checks/{reported_id}/screenshot");
    assert_eq!(
        app.get(&missing_png_path, &admin.access_token)
            .await
            .status(),
        reqwest::StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.get(&missing_png_path, &ordinary.access_token)
            .await
            .status(),
        reqwest::StatusCode::FORBIDDEN
    );

    app.drop_next_upload_response
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let lost = app
        .try_upload_zip(
            &scoped,
            &report_id.to_string(),
            &match_id.to_string(),
            &recording_id.to_string(),
            1,
            archive_bytes.clone(),
        )
        .await;
    match lost {
        Ok(response) => {
            let _ = response
                .bytes()
                .await
                .expect_err("intentional lost retry response");
        }
        Err(_) => {}
    }
    let retried_at = Utc::now();
    let retry = app
        .upload_zip(
            &scoped,
            &report_id.to_string(),
            &match_id.to_string(),
            &recording_id.to_string(),
            1,
            archive_bytes.clone(),
        )
        .await;
    assert_ready(retry).await;
    let processing_retry = app
        .put_json(
            &format!("/api/reports/{report_id}/archive"),
            &scoped,
            serde_json::json!({"status":"PROCESSING","error":null,"storageKey":null}),
        )
        .await;
    assert_eq!(processing_retry.status(), reqwest::StatusCode::CONFLICT);

    let ready_after = PlayerReport::find_by_id(report_id)
        .one(&app.db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ready_after.archive_status, "READY");
    assert_eq!(
        ready_after.archive_confirmed_at,
        ready_before.archive_confirmed_at
    );
    assert_eq!(
        ready_after.archive_updated_at,
        ready_before.archive_updated_at
    );
    assert_eq!(ready_after.updated_at, ready_before.updated_at);
    assert_eq!(ready_after.archive_sha256, ready_before.archive_sha256);
    assert_eq!(ready_after.archive_s3_key, ready_before.archive_s3_key);
    let prefix = format!("reports/{report_id}/");
    let keys = app.object_keys(&prefix).await;
    assert_eq!(keys.len(), 1);
    assert_eq!(app.object_bytes(&keys[0]).await, archive_bytes);
    let downloaded = app
        .get(
            &format!("/api/admin/reports/{report_id}/archive"),
            &admin.access_token,
        )
        .await;
    assert_eq!(downloaded.status(), reqwest::StatusCode::OK);
    assert_eq!(
        downloaded.bytes().await.unwrap().as_ref(),
        archive_bytes.as_slice()
    );
    assert_eq!(
        app.get(
            &format!("/api/admin/reports/{report_id}/archive"),
            &ordinary.access_token,
        )
        .await
        .status(),
        reqwest::StatusCode::FORBIDDEN
    );

    let final_detail = detail(&app, &admin, report_id).await;
    assert_eq!(
        role_check(&final_detail, "reporter")["materialsStatus"],
        "READY"
    );
    assert_eq!(
        role_check(&final_detail, "reported")["littlemiceStatus"],
        "failed_timeout"
    );

    let evidence = serde_json::json!({
        "schema": "stage-6-recovery-verification-v1",
        "oneOffDatabase": database_name,
        "reportId": report_id,
        "matchId": match_id,
        "recordingId": recording_id,
        "reporterCheckId": reporter_id,
        "reportedCheckId": reported_id,
        "reportedCreatedAt": reported_created_at,
        "pushExpiresAt": expires_at,
        "expiryObservedAt": observed_at,
        "expiryDelayMs": expiry_delay_ms,
        "card": {
            "reporter": {"deliveryStatus": "ACCEPTED", "materialsStatus": "READY", "littlemiceStatus": "passed"},
            "reported": {"deliveryStatus": "ACCEPTED", "materialsStatus": "FAILED", "littlemiceStatus": "failed_timeout", "materialsError": "push_timeout", "screenshotUrl": null, "screenshot2Url": null, "logUrl": null}
        },
        "listMatchesCard": true,
        "ordinaryForbidden": true,
        "archive": {
            "status": "READY",
            "sha256": sha256_hex(&archive_bytes),
            "objectCount": keys.len(),
            "lostResponseRetriedAt": retried_at,
            "identicalRetry": 200,
            "processingRetry": 409,
            "confirmedAtUnchanged": true,
            "updatedAtUnchanged": true,
            "downloadedBytes": archive_bytes.len()
        },
        "directStatusUpdateUsed": false,
        "productionUsed": false
    });
    drop(app);
    std::fs::write(&output, serde_json::to_vec_pretty(&evidence).unwrap())
        .expect("write recovery evidence");
    println!(
        "RECOVERY_PASS reportId={report_id} reporterCheckId={reporter_id} reportedCheckId={reported_id} expiryDelayMs={expiry_delay_ms} database={database_name}"
    );
}

async fn create_recovery_database() -> (String, String) {
    let admin_url = required_env("SVO_STAGE6_RECOVERY_ADMIN_URL");
    assert!(
        admin_url.contains("@127.0.0.1:") || admin_url.contains("@localhost:"),
        "refusing non-loopback recovery admin URL"
    );
    let admin = connect_db(&DatabaseConfig {
        db_url: admin_url.clone(),
    })
    .await
    .expect("connect recovery administrator");
    let name = format!("stage6_recovery_{}", Uuid::new_v4().simple());
    admin
        .execute(Statement::from_string(
            DatabaseBackend::Postgres,
            format!("CREATE DATABASE \"{name}\""),
        ))
        .await
        .expect("create one-off recovery database");
    let base = admin_url
        .rsplit_once('/')
        .expect("database URL path")
        .0
        .to_string();
    (name.clone(), format!("{base}/{name}"))
}

async fn create_lm_check(app: &LiveApp, owner: &str, player_uuid: &str) -> serde_json::Value {
    let response = app
        .post_json(
            "/api/littlemice/checks",
            owner,
            serde_json::json!({"playerUuid": player_uuid}),
        )
        .await;
    assert!(response.status().is_success());
    response.json().await.unwrap()
}

async fn deliver(app: &LiveApp, owner: &str, report_id: Uuid, role: &str, check_id: &str) {
    let response = app
        .put_json(
            &format!("/api/reports/{report_id}/checks/{role}/delivery"),
            owner,
            serde_json::json!({"status":"ACCEPTED","checkId":check_id,"failureReason":null}),
        )
        .await;
    assert!(response.status().is_success());
}

async fn push_png(app: &LiveApp, check: &serde_json::Value, file_name: &str, png: Vec<u8>) {
    let push_url = check["pushUrl"].as_str().expect("push URL");
    let part = reqwest::multipart::Part::bytes(png)
        .file_name(file_name.to_string())
        .mime_str("image/png")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("screenshot", part);
    let response = app
        .client
        .post(push_url)
        .multipart(form)
        .send()
        .await
        .expect("LM push");
    assert!(response.status().is_success());
}

async fn detail(app: &LiveApp, admin: &IssuedUser, report_id: Uuid) -> serde_json::Value {
    let response = app
        .get(
            &format!("/api/admin/reports/{report_id}"),
            &admin.access_token,
        )
        .await;
    assert!(response.status().is_success());
    response.json().await.unwrap()
}

fn role_check<'a>(body: &'a serde_json::Value, role: &str) -> &'a serde_json::Value {
    body["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["role"] == role)
        .unwrap_or_else(|| panic!("missing role {role}"))
}

async fn wait_for_expiry(
    app: &LiveApp,
    admin: &IssuedUser,
    report_id: Uuid,
) -> (serde_json::Value, DateTime<Utc>) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let detail = detail(app, admin, report_id).await;
        if role_check(&detail, "reported")["littlemiceStatus"] == "failed_timeout" {
            return (detail, Utc::now());
        }
        assert!(tokio::time::Instant::now() < deadline, "LM expiry timeout");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

async fn expect_forbidden(app: &LiveApp, ordinary: &IssuedUser, report_id: Uuid) {
    assert_eq!(
        app.get(
            &format!("/api/admin/reports/{report_id}"),
            &ordinary.access_token
        )
        .await
        .status(),
        reqwest::StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.get(
            &format!("/api/admin/reports?q={report_id}&perPage=5"),
            &ordinary.access_token,
        )
        .await
        .status(),
        reqwest::StatusCode::FORBIDDEN
    );
}

async fn assert_ready(response: reqwest::Response) {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    assert!(status.is_success(), "archive retry failed {status}: {body}");
    let body: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["status"], "READY");
    assert_eq!(body["ready"], true);
}
