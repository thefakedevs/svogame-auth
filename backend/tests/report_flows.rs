mod common;

use std::io::{Cursor, Write};
use std::sync::Arc;

use auth::entities::{
    LittlemiceCheck, LittlemiceCheckActiveModel, PlayerReport, PlayerReportActiveModel,
    PlayerReportCheck, PlayerReportCheckColumn, PlayerReportModel,
};
use auth::services::libertybans::{
    LibertyBansError, LibertyBansHistoryProvider, LibertyBansPunishment,
};
use auth::services::site_accounts::{
    SiteAccount, SiteAccountError, SiteAccountResolver, UnconfiguredSiteAccountResolver,
};
use common::{MultipartPart, TestApp};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseBackend, EntityTrait,
    PaginatorTrait, QueryFilter, Statement,
};
use serial_test::serial;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const REPORTER: &str = "11111111-1111-4111-8111-111111111111";
const REPORTED: &str = "22222222-2222-4222-8222-222222222222";
const OTHER_PLAYER: &str = "33333333-3333-4333-8333-333333333333";
const MATCH_ID: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const REPORT_ID: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const RECORDING_ID: &str = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
const ALT_RECORDING_ID: &str = "ffffffff-ffff-4fff-8fff-ffffffffffff";
const STAGE1_ZIP: &[u8] = include_bytes!("../../../Neoplay/stage-1-artifacts/long-10200.zip");

struct SyntheticLibertyBansProvider {
    reported_unavailable: bool,
}

#[async_trait::async_trait]
impl LibertyBansHistoryProvider for SyntheticLibertyBansProvider {
    async fn history(
        &self,
        player_uuid: Uuid,
    ) -> Result<Vec<LibertyBansPunishment>, LibertyBansError> {
        if player_uuid == Uuid::parse_str(REPORTED).expect("reported UUID")
            && self.reported_unavailable
        {
            return Err(LibertyBansError::Unavailable);
        }
        if player_uuid == Uuid::parse_str(REPORTER).expect("reporter UUID") {
            return Ok(vec![LibertyBansPunishment {
                id: "synthetic-punishment-1".to_string(),
                punishment_type: "BAN".to_string(),
                state: "EXPIRED".to_string(),
                reason: Some("synthetic punishment reason".to_string()),
                created_at: Some(
                    chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                        .expect("synthetic date")
                        .with_timezone(&chrono::Utc),
                ),
                expires_at: Some(
                    chrono::DateTime::parse_from_rfc3339("2026-01-02T00:00:00Z")
                        .expect("synthetic date")
                        .with_timezone(&chrono::Utc),
                ),
                revoked_at: None,
            }]);
        }
        Ok(Vec::new())
    }
}

struct FailingSiteAccountResolver;

#[async_trait::async_trait]
impl SiteAccountResolver for FailingSiteAccountResolver {
    async fn resolve_many(
        &self,
        _db: &sea_orm::DatabaseConnection,
        _player_uuids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, SiteAccount>, SiteAccountError> {
        Err(SiteAccountError::Unavailable)
    }
}

fn report_body() -> serde_json::Value {
    serde_json::json!({
        "reportId": REPORT_ID,
        "matchId": MATCH_ID,
        "reporter": {"uuid": REPORTER, "name": "ReporterSyn", "team": "red"},
        "reported": {"uuid": REPORTED, "name": "ReportedSyn", "team": "blue"},
        "map": "synthetic-arena",
        "mode": "synthetic-duel",
        "reason": "synthetic suspicion",
        "submittedAt": "2027-01-01T12:00:00Z",
        "recordTick": 10020
    })
}

async fn create_littlemice_check(
    app: &TestApp,
    token: &str,
    player_uuid: &str,
) -> serde_json::Value {
    let response = app
        .post_json(
            "/api/littlemice/checks",
            token,
            serde_json::json!({"playerUuid": player_uuid}),
        )
        .await;
    assert!(
        response.status().is_success(),
        "{}",
        response.text().await.unwrap_or_default()
    );
    response.json().await.expect("LittleMice check JSON")
}

async fn create_report(app: &TestApp, token: &str) -> serde_json::Value {
    let response = app.post_json("/api/reports", token, report_body()).await;
    assert!(
        response.status().is_success(),
        "{}",
        response.text().await.unwrap_or_default()
    );
    response.json().await.expect("report JSON")
}

async fn report_count(app: &TestApp) -> u64 {
    PlayerReport::find()
        .count(&app.db)
        .await
        .expect("count reports")
}

async fn check_count(app: &TestApp) -> u64 {
    PlayerReportCheck::find()
        .count(&app.db)
        .await
        .expect("count report checks")
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn flashback_metadata(total_ticks: u64) -> String {
    format!(
        "{{\"uuid\":\"6111a869-a950-4284-b68e-5cff52119ff7\",\"version\":\"1.21.1\",\"protocol_version\":767,\"total_ticks\":{total_ticks},\"markers\":{{}},\"chunks\":{{\"c0.flashback\":{{\"duration\":{total_ticks},\"forcePlayerSnapshot\":false}}}}}}"
    )
}

fn make_flashback_zip(metadata: &str, chunk: &[u8]) -> Vec<u8> {
    let total_ticks =
        serde_json::from_str::<serde_json::Value>(metadata).expect("metadata JSON")["total_ticks"]
            .as_u64()
            .expect("total ticks");
    let mut valid_chunk = Vec::new();
    valid_chunk.extend_from_slice(&(-0x287F177C_i32).to_be_bytes());
    valid_chunk.push(2); // next_tick and game_packet action IDs
    for id in ["flashback:action/next_tick", "flashback:action/game_packet"] {
        assert!(id.len() < 128);
        valid_chunk.push(id.len() as u8);
        valid_chunk.extend_from_slice(id.as_bytes());
    }
    valid_chunk.extend_from_slice(&0_i32.to_be_bytes()); // empty snapshot
    valid_chunk.push(1); // game_packet ordinal
    valid_chunk.extend_from_slice(&(chunk.len() as i32).to_be_bytes());
    valid_chunk.extend_from_slice(chunk);
    for _ in 0..total_ticks {
        valid_chunk.push(0); // next_tick ordinal
        valid_chunk.extend_from_slice(&0_i32.to_be_bytes());
    }

    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer
        .start_file("metadata.json", options)
        .expect("start metadata");
    writer
        .write_all(metadata.as_bytes())
        .expect("write metadata");
    writer
        .start_file("c0.flashback", options)
        .expect("start chunk");
    writer.write_all(&valid_chunk).expect("write chunk");
    writer
        .start_file("level_chunk_caches/0", options)
        .expect("start cache");
    writer.write_all(b"synthetic-cache").expect("write cache");
    writer.finish().expect("finish ZIP").into_inner()
}

async fn upload_zip(
    app: &TestApp,
    token: &str,
    report_id: &str,
    match_id: &str,
    recording_id: &str,
    record_tick: i64,
    bytes: &[u8],
    sha256: &str,
) -> reqwest::Response {
    let url = app.url(&format!("/api/reports/{report_id}/archive/content"));
    let token = token.to_string();
    let match_id = match_id.to_string();
    let recording_id = recording_id.to_string();
    let sha256 = sha256.to_string();
    let bytes = bytes.to_vec();
    app.send_with_retry(|| {
        app.client
            .put(&url)
            .bearer_auth(&token)
            .header(reqwest::header::CONTENT_TYPE, "application/zip")
            .header("X-Match-Id", &match_id)
            .header("X-Recording-Id", &recording_id)
            .header("X-Record-Tick", record_tick.to_string())
            .header("X-Archive-Sha256", &sha256)
            .body(bytes.clone())
    })
    .await
}

async fn upload_stage1(
    app: &TestApp,
    token: &str,
    report_id: &str,
    recording_id: &str,
) -> reqwest::Response {
    upload_zip(
        app,
        token,
        report_id,
        MATCH_ID,
        recording_id,
        10020,
        STAGE1_ZIP,
        &sha256_hex(STAGE1_ZIP),
    )
    .await
}

async fn create_report_with_id(
    app: &TestApp,
    token: &str,
    report_id: &str,
    record_tick: Option<i64>,
) -> serde_json::Value {
    let mut body = report_body();
    body["reportId"] = serde_json::json!(report_id);
    body["recordTick"] = serde_json::json!(record_tick);
    let response = app.post_json("/api/reports", token, body).await;
    assert!(
        response.status().is_success(),
        "{}",
        response.text().await.unwrap_or_default()
    );
    response.json().await.expect("report JSON")
}

async fn report_model(app: &TestApp, report_id: &str) -> PlayerReportModel {
    PlayerReport::find_by_id(Uuid::parse_str(report_id).expect("report UUID"))
        .one(&app.db)
        .await
        .expect("load report")
        .expect("report exists")
}

#[tokio::test]
#[serial]
async fn openapi_documents_report_routes() {
    let app = TestApp::spawn().await;
    let openapi = app.get_json_value_without_auth("/api/openapi.json").await;
    let paths = openapi["paths"].as_object().expect("paths object");
    for path in [
        "/api/reports",
        "/api/reports/{report_id}/checks/{role}/delivery",
        "/api/reports/{report_id}/record-tick",
        "/api/reports/{report_id}/archive",
        "/api/reports/{report_id}/archive/content",
        "/api/admin/reports",
        "/api/admin/reports/{report_id}",
        "/api/admin/reports/{report_id}/history",
        "/api/admin/reports/{report_id}/navigation",
        "/api/admin/reports/{report_id}/archive",
    ] {
        assert!(paths.contains_key(path), "missing OpenAPI path: {path}");
    }
    let tags = openapi["tags"].as_array().expect("tags");
    assert!(tags.iter().any(|tag| tag["name"] == "reports"));
}

#[tokio::test]
#[serial]
async fn review_requires_admin_and_cannot_overwrite_another_decision() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ReportAdmin", true, &[]).await;
    let service = app.create_service_token(&admin, "review-service").await;
    create_report(&app, &service).await;
    let path = format!("/api/admin/reports/{REPORT_ID}/decision");
    let body = serde_json::json!({"status":"REJECTED"});
    assert!(!app.post_json(&path, &service, body.clone()).await.status().is_success());
    assert_eq!(report_model(&app, REPORT_ID).await.review_status, "PENDING");
    assert!(app.post_json(&path, &admin.access_token, body).await.status().is_success());
    assert_eq!(app.post_json(&path, &admin.access_token, serde_json::json!({"status":"REVIEWED"})).await.status(), reqwest::StatusCode::CONFLICT);
    assert_eq!(report_model(&app, REPORT_ID).await.review_status, "REJECTED");
}

#[tokio::test]
#[serial]
async fn report_is_saved_without_materials_and_repeat_is_idempotent() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ReportAdmin", true, &[]).await;
    let user = app.issue_user_token("ReportUser", false, &[]).await;
    let service = app
        .create_service_token(&admin, "report-service-basic")
        .await;

    let forbidden = app
        .post_json("/api/reports", &user.access_token, report_body())
        .await;
    assert_eq!(forbidden.status(), reqwest::StatusCode::FORBIDDEN);

    let created = create_report(&app, &service).await;
    assert_eq!(created["id"], REPORT_ID);
    assert_eq!(created["matchId"], MATCH_ID);
    assert_eq!(created["recordTick"], 10020);
    assert_eq!(created["archiveStatus"], "PENDING");
    assert_eq!(created["checks"].as_array().expect("checks").len(), 2);
    for check in created["checks"].as_array().expect("checks") {
        assert_eq!(check["deliveryStatus"], "NOT_REQUESTED");
        assert!(check["checkId"].is_null());
    }

    let repeated = app.post_json("/api/reports", &service, report_body()).await;
    assert!(repeated.status().is_success());
    assert_eq!(report_count(&app).await, 1);
    assert_eq!(check_count(&app).await, 2);

    let mut changed = report_body();
    changed["reason"] = serde_json::json!("different immutable reason");
    let conflict = app.post_json("/api/reports", &service, changed).await;
    assert_eq!(conflict.status(), reqwest::StatusCode::CONFLICT);
    assert_eq!(report_count(&app).await, 1);

    let service_admin = app.get_json("/api/admin/reports/{invalid}", &service).await;
    assert_eq!(service_admin.status(), reqwest::StatusCode::FORBIDDEN);
    let user_admin = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &user.access_token,
        )
        .await;
    assert_eq!(user_admin.status(), reqwest::StatusCode::FORBIDDEN);

    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await;
    assert!(
        detail.status().is_success(),
        "{}",
        detail.text().await.unwrap_or_default()
    );
    let detail: serde_json::Value = detail.json().await.expect("detail JSON");
    assert_eq!(detail["map"], "synthetic-arena");
    assert_eq!(detail["mode"], "synthetic-duel");
    assert_eq!(detail["reporter"]["team"], "red");
    assert_eq!(detail["reported"]["team"], "blue");
    assert_eq!(detail["archive"]["ready"], false);
    for check in detail["checks"].as_array().expect("detail checks") {
        assert_eq!(check["materialsStatus"], "NOT_REQUESTED");
        assert!(check["screenshotUrl"].is_null());
    }
    let serialized = serde_json::to_string(&detail).expect("serialize detail");
    assert!(!serialized.contains("serviceTokenId"));
    assert!(!serialized.contains("storageKey"));
    assert!(!serialized.contains("pushUrl"));
}

#[tokio::test]
#[serial]
async fn concurrent_identical_delivery_creates_one_report_and_two_checks() {
    let app = TestApp::spawn().await;
    let admin = app
        .issue_user_token("ReportConcurrentAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "report-service-concurrent")
        .await;
    let url = app.url("/api/reports");
    let body = report_body();

    let mut tasks = Vec::new();
    for _ in 0..8 {
        let client = app.client.clone();
        let url = url.clone();
        let token = service.clone();
        let body = body.clone();
        tasks.push(tokio::spawn(async move {
            client
                .post(url)
                .bearer_auth(token)
                .json(&body)
                .send()
                .await
                .expect("concurrent report request")
                .status()
        }));
    }
    for task in tasks {
        let status = task.await.expect("join concurrent request");
        assert!(status.is_success(), "concurrent status: {status}");
    }
    assert_eq!(report_count(&app).await, 1);
    assert_eq!(check_count(&app).await, 2);
}

#[tokio::test]
#[serial]
async fn delivery_results_are_independent_and_late_conflicts_do_not_overwrite() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ReportDeliveryAdmin", true, &[]).await;
    let service = app
        .create_service_token(&admin, "report-service-delivery")
        .await;
    let foreign = app
        .create_service_token(&admin, "report-service-foreign")
        .await;
    let reporter_check = create_littlemice_check(&app, &service, REPORTER).await;
    let reported_check = create_littlemice_check(&app, &service, REPORTED).await;
    let reporter_check_id = reporter_check["id"].as_str().expect("reporter check ID");
    let reported_check_id = reported_check["id"].as_str().expect("reported check ID");
    create_report(&app, &service).await;

    let reporter_path = format!("/api/reports/{REPORT_ID}/checks/reporter/delivery");
    let accepted_body = serde_json::json!({
        "status": "ACCEPTED",
        "checkId": reporter_check_id,
        "failureReason": null
    });
    let accepted = app
        .put_json(&reporter_path, &service, accepted_body.clone())
        .await;
    assert!(
        accepted.status().is_success(),
        "{}",
        accepted.text().await.unwrap_or_default()
    );
    let repeated = app.put_json(&reporter_path, &service, accepted_body).await;
    assert!(repeated.status().is_success());

    let reported_path = format!("/api/reports/{REPORT_ID}/checks/reported/delivery");
    let busy = app
        .put_json(
            &reported_path,
            &service,
            serde_json::json!({"status": "BUSY", "checkId": null}),
        )
        .await;
    assert!(busy.status().is_success());
    let busy_body: serde_json::Value = busy.json().await.expect("BUSY JSON");
    assert!(busy_body["checkId"].is_null());

    let late = app
        .put_json(
            &reporter_path,
            &service,
            serde_json::json!({
                "status": "SEND_FAILED",
                "checkId": reporter_check_id,
                "failureReason": "late conflicting result"
            }),
        )
        .await;
    assert_eq!(late.status(), reqwest::StatusCode::CONFLICT);

    let late_busy = app
        .put_json(
            &reported_path,
            &service,
            serde_json::json!({"status": "ACCEPTED", "checkId": reported_check_id}),
        )
        .await;
    assert_eq!(late_busy.status(), reqwest::StatusCode::CONFLICT);

    let foreign_update = app
        .put_json(
            &reported_path,
            &foreign,
            serde_json::json!({"status": "CONTROLLER_ABSENT"}),
        )
        .await;
    assert_eq!(foreign_update.status(), reqwest::StatusCode::FORBIDDEN);

    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("detail JSON");
    let checks = detail["checks"].as_array().expect("checks");
    let reporter = checks
        .iter()
        .find(|check| check["role"] == "reporter")
        .expect("reporter check");
    let reported = checks
        .iter()
        .find(|check| check["role"] == "reported")
        .expect("reported check");
    assert_eq!(reporter["deliveryStatus"], "ACCEPTED");
    assert_eq!(reporter["checkId"], reporter_check_id);
    assert_eq!(reported["deliveryStatus"], "BUSY");
    assert!(reported["checkId"].is_null());
}

#[tokio::test]
#[serial]
async fn check_id_rules_and_material_ownership_are_enforced() {
    let app = TestApp::spawn().await;
    let admin = app
        .issue_user_token("ReportOwnershipAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "report-service-ownership")
        .await;
    let reporter_check = create_littlemice_check(&app, &service, REPORTER).await;
    let reporter_check_id = reporter_check["id"].as_str().expect("check ID");
    create_report(&app, &service).await;
    let path = format!("/api/reports/{REPORT_ID}/checks/reporter/delivery");

    let missing_id = app
        .put_json(&path, &service, serde_json::json!({"status": "ACCEPTED"}))
        .await;
    assert_eq!(missing_id.status(), reqwest::StatusCode::BAD_REQUEST);
    let busy_with_id = app
        .put_json(
            &path,
            &service,
            serde_json::json!({"status": "BUSY", "checkId": reporter_check_id}),
        )
        .await;
    assert_eq!(busy_with_id.status(), reqwest::StatusCode::BAD_REQUEST);

    let reported_path = format!("/api/reports/{REPORT_ID}/checks/reported/delivery");
    let wrong_player = app
        .put_json(
            &reported_path,
            &service,
            serde_json::json!({"status": "ACCEPTED", "checkId": reporter_check_id}),
        )
        .await;
    assert_eq!(wrong_player.status(), reqwest::StatusCode::FORBIDDEN);

    let own = app
        .put_json(
            &path,
            &service,
            serde_json::json!({"status": "ACCEPTED", "checkId": reporter_check_id}),
        )
        .await;
    assert!(own.status().is_success());

    let second_report = report_body();
    let second_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let mut second_report = second_report;
    second_report["reportId"] = serde_json::json!(second_id);
    let created_second = app.post_json("/api/reports", &service, second_report).await;
    assert!(created_second.status().is_success());
    let duplicate_link = app
        .put_json(
            &format!("/api/reports/{second_id}/checks/reporter/delivery"),
            &service,
            serde_json::json!({"status": "ACCEPTED", "checkId": reporter_check_id}),
        )
        .await;
    assert_eq!(duplicate_link.status(), reqwest::StatusCode::CONFLICT);

    let used_elsewhere = PlayerReportCheck::find()
        .filter(
            PlayerReportCheckColumn::CheckId.eq(Uuid::parse_str(reporter_check_id).expect("UUID")),
        )
        .count(&app.db)
        .await
        .expect("count linked check");
    assert_eq!(used_elsewhere, 1);
}

#[tokio::test]
#[serial]
async fn record_tick_can_arrive_after_report_creation_without_breaking_retries() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ReportTickAdmin", true, &[]).await;
    let service = app
        .create_service_token(&admin, "report-service-tick")
        .await;
    let foreign = app
        .create_service_token(&admin, "report-service-tick-foreign")
        .await;
    let mut initial = report_body();
    initial["recordTick"] = serde_json::Value::Null;
    let created = app
        .post_json("/api/reports", &service, initial.clone())
        .await;
    assert!(created.status().is_success());
    let created: serde_json::Value = created.json().await.expect("created JSON");
    assert!(created["recordTick"].is_null());

    let path = format!("/api/reports/{REPORT_ID}/record-tick");
    let negative = app
        .put_json(&path, &service, serde_json::json!({"recordTick": -1}))
        .await;
    assert_eq!(negative.status(), reqwest::StatusCode::BAD_REQUEST);
    for _ in 0..2 {
        let response = app
            .put_json(&path, &service, serde_json::json!({"recordTick": 10020}))
            .await;
        assert!(response.status().is_success());
        let body: serde_json::Value = response.json().await.expect("tick JSON");
        assert_eq!(body["recordTick"], 10020);
    }
    let conflict = app
        .put_json(&path, &service, serde_json::json!({"recordTick": 10021}))
        .await;
    assert_eq!(conflict.status(), reqwest::StatusCode::CONFLICT);
    let foreign_response = app
        .put_json(&path, &foreign, serde_json::json!({"recordTick": 10020}))
        .await;
    assert_eq!(foreign_response.status(), reqwest::StatusCode::FORBIDDEN);

    let repeated_creation = app.post_json("/api/reports", &service, initial).await;
    assert!(repeated_creation.status().is_success());
    let repeated_creation: serde_json::Value = repeated_creation
        .json()
        .await
        .expect("repeated creation JSON");
    assert_eq!(repeated_creation["recordTick"], 10020);

    let mut different_tick = report_body();
    different_tick["recordTick"] = serde_json::json!(99);
    let different_creation = app
        .post_json("/api/reports", &service, different_tick)
        .await;
    assert_eq!(different_creation.status(), reqwest::StatusCode::CONFLICT);
}

#[tokio::test]
#[serial]
async fn post_id_error_keeps_own_id_and_archive_is_independent() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ReportArchiveAdmin", true, &[]).await;
    let service = app
        .create_service_token(&admin, "report-service-archive")
        .await;
    let reporter_check = create_littlemice_check(&app, &service, REPORTER).await;
    let check_id = reporter_check["id"].as_str().expect("check ID");
    create_report(&app, &service).await;

    let failed = app
        .put_json(
            &format!("/api/reports/{REPORT_ID}/checks/reporter/delivery"),
            &service,
            serde_json::json!({
                "status": "SEND_FAILED",
                "checkId": check_id,
                "failureReason": "synthetic send failure"
            }),
        )
        .await;
    assert!(failed.status().is_success());
    let failed: serde_json::Value = failed.json().await.expect("failure JSON");
    assert_eq!(failed["checkId"], check_id);
    assert_eq!(failed["failureReason"], "synthetic send failure");

    let absent = app
        .put_json(
            &format!("/api/reports/{REPORT_ID}/checks/reported/delivery"),
            &service,
            serde_json::json!({"status": "CONTROLLER_ABSENT"}),
        )
        .await;
    assert!(absent.status().is_success());

    for status in ["PROCESSING", "FAILED", "UNAVAILABLE"] {
        let response = app
            .put_json(
                &format!("/api/reports/{REPORT_ID}/archive"),
                &service,
                serde_json::json!({
                    "status": status,
                    "error": "synthetic export status",
                    "storageKey": null
                }),
            )
            .await;
        assert!(
            response.status().is_success(),
            "{}",
            response.text().await.unwrap_or_default()
        );
        let body: serde_json::Value = response.json().await.expect("archive JSON");
        assert_eq!(body["status"], status);
        assert_eq!(body["ready"], false);
        assert!(body.get("storageKey").is_none());
    }

    for body in [
        serde_json::json!({"status": "READY", "storageKey": null}),
        serde_json::json!({
            "status": "PROCESSING",
            "storageKey": "private/synthetic-report.zip"
        }),
    ] {
        let response = app
            .put_json(&format!("/api/reports/{REPORT_ID}/archive"), &service, body)
            .await;
        assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
    }

    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("detail JSON");
    assert_eq!(detail["archive"]["status"], "UNAVAILABLE");
    assert_eq!(detail["archive"]["ready"], false);
    assert!(
        !serde_json::to_string(&detail)
            .expect("serialize detail")
            .contains("private/synthetic-report.zip")
    );
    let checks = detail["checks"].as_array().expect("checks");
    let reporter = checks
        .iter()
        .find(|check| check["role"] == "reporter")
        .expect("reporter");
    let reported = checks
        .iter()
        .find(|check| check["role"] == "reported")
        .expect("reported");
    assert_eq!(reporter["deliveryStatus"], "SEND_FAILED");
    assert_eq!(reported["deliveryStatus"], "CONTROLLER_ABSENT");
}

#[tokio::test]
#[serial]
async fn materials_are_independent_and_mismatched_littlemice_player_is_hidden() {
    let app = TestApp::spawn().await;
    let admin = app
        .issue_user_token("ReportMaterialsAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "report-service-materials")
        .await;
    let reporter_check = create_littlemice_check(&app, &service, REPORTER).await;
    let reported_check = create_littlemice_check(&app, &service, REPORTED).await;
    let reporter_check_id = reporter_check["id"]
        .as_str()
        .expect("reporter ID")
        .to_string();
    let reported_check_id = reported_check["id"]
        .as_str()
        .expect("reported ID")
        .to_string();
    create_report(&app, &service).await;

    for (role, check_id) in [
        ("reporter", &reporter_check_id),
        ("reported", &reported_check_id),
    ] {
        let response = app
            .put_json(
                &format!("/api/reports/{REPORT_ID}/checks/{role}/delivery"),
                &service,
                serde_json::json!({"status": "ACCEPTED", "checkId": check_id}),
            )
            .await;
        assert!(response.status().is_success());
    }

    let push_url = reporter_check["pushUrl"].as_str().expect("push URL");
    let push_path = push_url.strip_prefix(&app.address).expect("same host");
    let upload = app
        .post_multipart_without_auth_fields(
            push_path,
            vec![MultipartPart::File {
                name: "screenshot".to_string(),
                file_name: "synthetic.png".to_string(),
                content_type: "image/png".to_string(),
                bytes: b"synthetic-image".to_vec(),
            }],
        )
        .await;
    assert!(upload.status().is_success());

    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("detail JSON");
    let checks = detail["checks"].as_array().expect("checks");
    let reporter = checks
        .iter()
        .find(|check| check["role"] == "reporter")
        .expect("reporter");
    let reported = checks
        .iter()
        .find(|check| check["role"] == "reported")
        .expect("reported");
    assert_eq!(reporter["materialsStatus"], "READY");
    assert!(reporter["screenshotUrl"].as_str().is_some());
    assert_eq!(reported["materialsStatus"], "PENDING");
    assert!(reported["screenshotUrl"].is_null());

    let model = LittlemiceCheck::find_by_id(Uuid::parse_str(&reporter_check_id).expect("UUID"))
        .one(&app.db)
        .await
        .expect("load LittleMice")
        .expect("LittleMice exists");
    let mut active: LittlemiceCheckActiveModel = model.into();
    active.player_uuid = Set(Uuid::parse_str(OTHER_PLAYER).expect("UUID"));
    active
        .update(&app.db)
        .await
        .expect("tamper synthetic ownership");

    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("tampered detail JSON");
    let reporter = detail["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .find(|check| check["role"] == "reporter")
        .expect("reporter");
    assert_eq!(reporter["materialsStatus"], "UNAVAILABLE");
    assert!(reporter["screenshotUrl"].is_null());
    assert!(reporter["littlemiceUrl"].is_null());
}

#[tokio::test]
#[serial]
async fn history_separates_two_players_current_report_and_site_states() {
    let app = TestApp::spawn_with_libertybans_provider(Arc::new(SyntheticLibertyBansProvider {
        reported_unavailable: false,
    }))
    .await;
    let admin = app.issue_user_token("ReportHistoryAdmin", true, &[]).await;
    let user = app.issue_user_token("ReportHistoryUser", false, &[]).await;
    let service = app
        .create_service_token(&admin, "report-service-history")
        .await;
    app.issue_user_token_with_id(
        "ReporterSyn",
        REPORTER,
        Some("https://avatars.test/reporter.png"),
    )
    .await;
    app.issue_user_token_with_id(
        "ReportedSyn",
        REPORTED,
        Some("https://avatars.test/reported.png"),
    )
    .await;

    for (report_id, submitted_at, reporter, reported) in [
        (
            "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
            "2026-12-31T12:00:00Z",
            REPORTER,
            OTHER_PLAYER,
        ),
        (
            "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
            "2026-12-30T12:00:00Z",
            OTHER_PLAYER,
            REPORTED,
        ),
    ] {
        let mut previous = report_body();
        previous["reportId"] = serde_json::json!(report_id);
        previous["submittedAt"] = serde_json::json!(submitted_at);
        previous["reporter"]["uuid"] = serde_json::json!(reporter);
        previous["reported"]["uuid"] = serde_json::json!(reported);
        let response = app.post_json("/api/reports", &service, previous).await;
        assert!(response.status().is_success());
    }
    create_report(&app, &service).await;

    let granted = app
        .grant_user_restriction(&admin, REPORTER, "upload_skin", "synthetic grant")
        .await;
    assert!(granted.status().is_success());
    let revoked = app
        .revoke_user_restriction(&admin, REPORTER, "upload_skin", "synthetic revoke")
        .await;
    assert!(revoked.status().is_success());
    let active = app
        .grant_user_restriction(&admin, REPORTED, "join_squad", "synthetic active")
        .await;
    assert!(active.status().is_success());

    let history_path = format!("/api/admin/reports/{REPORT_ID}/history");
    let forbidden = app.get_json(&history_path, &user.access_token).await;
    assert_eq!(forbidden.status(), reqwest::StatusCode::FORBIDDEN);
    let service_forbidden = app.get_json(&history_path, &service).await;
    assert_eq!(service_forbidden.status(), reqwest::StatusCode::FORBIDDEN);

    let response = app.get_json(&history_path, &admin.access_token).await;
    assert!(
        response.status().is_success(),
        "{}",
        response.text().await.unwrap_or_default()
    );
    let history: serde_json::Value = response.json().await.expect("history JSON");
    let reporter = &history["reporter"];
    let reported = &history["reported"];
    assert_eq!(reporter["player"]["siteAccountId"], REPORTER);
    assert_eq!(
        reporter["player"]["avatarUrl"],
        "https://avatars.test/reporter.png"
    );
    assert_eq!(reported["player"]["siteAccountId"], REPORTED);
    assert_eq!(reporter["site"]["status"], "ok");
    assert_eq!(reported["site"]["status"], "ok");

    let reporter_reports = reporter["reports"]["items"]
        .as_array()
        .expect("reporter reports");
    assert_eq!(reporter_reports.len(), 1);
    assert_eq!(
        reporter_reports[0]["id"],
        "cccccccc-cccc-4ccc-8ccc-cccccccccccc"
    );
    assert_eq!(reporter_reports[0]["role"], "reporter");
    assert_eq!(reporter_reports[0]["otherPlayerUuid"], OTHER_PLAYER);
    assert_eq!(reporter_reports[0]["source"], "report");
    let reported_reports = reported["reports"]["items"]
        .as_array()
        .expect("reported reports");
    assert_eq!(reported_reports.len(), 1);
    assert_eq!(
        reported_reports[0]["id"],
        "dddddddd-dddd-4ddd-8ddd-dddddddddddd"
    );
    assert_eq!(reported_reports[0]["role"], "reported");
    assert_eq!(reported_reports[0]["otherPlayerUuid"], OTHER_PLAYER);

    let reporter_site = reporter["site"]["items"].as_array().expect("reporter site");
    assert_eq!(reporter_site.len(), 1);
    assert_eq!(reporter_site[0]["restrictionKey"], "upload_skin");
    assert_eq!(reporter_site[0]["state"], "revoked");
    assert_eq!(reporter_site[0]["reason"], "synthetic grant");
    assert_eq!(reporter_site[0]["revocationReason"], "synthetic revoke");
    assert!(reporter_site[0]["grantedAt"].as_str().is_some());
    assert!(reporter_site[0]["revokedAt"].as_str().is_some());
    let reported_site = reported["site"]["items"].as_array().expect("reported site");
    assert_eq!(reported_site.len(), 1);
    assert_eq!(reported_site[0]["restrictionKey"], "join_squad");
    assert_eq!(reported_site[0]["state"], "active");
    assert!(reported_site[0]["revokedAt"].is_null());

    assert_eq!(reporter["libertybans"]["status"], "ok");
    assert_eq!(
        reporter["libertybans"]["items"]
            .as_array()
            .expect("LB items")
            .len(),
        1
    );
    assert_eq!(reporter["libertybans"]["items"][0]["source"], "libertybans");
    assert_eq!(reporter["libertybans"]["items"][0]["state"], "EXPIRED");
    assert_eq!(reported["libertybans"]["status"], "ok");
    assert_eq!(
        reported["libertybans"]["items"]
            .as_array()
            .expect("empty LB")
            .len(),
        0
    );
    assert!(reported["libertybans"]["message"].is_null());
}

#[tokio::test]
#[serial]
async fn libertybans_unavailable_and_unconfigured_are_distinct_from_empty_history() {
    let app = TestApp::spawn_with_libertybans_provider(Arc::new(SyntheticLibertyBansProvider {
        reported_unavailable: true,
    }))
    .await;
    let admin = app
        .issue_user_token("ReportUnavailableAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "report-service-unavailable")
        .await;
    create_report(&app, &service).await;
    let history: serde_json::Value = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/history"),
            &admin.access_token,
        )
        .await
        .json()
        .await
        .expect("unavailable history JSON");
    assert_eq!(history["reporter"]["libertybans"]["status"], "ok");
    assert_eq!(history["reported"]["libertybans"]["status"], "unavailable");
    assert_eq!(
        history["reported"]["libertybans"]["items"]
            .as_array()
            .expect("items")
            .len(),
        0
    );
    assert!(
        history["reported"]["libertybans"]["message"]
            .as_str()
            .is_some()
    );
    drop(app);

    let app = TestApp::spawn().await;
    let admin = app
        .issue_user_token("ReportUnconfiguredAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "report-service-unconfigured")
        .await;
    create_report(&app, &service).await;
    let history: serde_json::Value = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/history"),
            &admin.access_token,
        )
        .await
        .json()
        .await
        .expect("unconfigured history JSON");
    for role in ["reporter", "reported"] {
        assert_eq!(history[role]["reports"]["status"], "ok");
        assert_eq!(
            history[role]["reports"]["items"]
                .as_array()
                .expect("reports")
                .len(),
            0
        );
        assert_eq!(history[role]["site"]["status"], "unavailable");
        assert!(history[role]["player"]["siteAccountId"].is_null());
        assert!(history[role]["player"]["avatarUrl"].is_null());
        assert_eq!(
            history[role]["site"]["items"]
                .as_array()
                .expect("site")
                .len(),
            0
        );
        assert_eq!(history[role]["libertybans"]["status"], "unconfigured");
        assert_eq!(
            history[role]["libertybans"]["items"]
                .as_array()
                .expect("LB")
                .len(),
            0
        );
        assert!(history[role]["libertybans"]["message"].as_str().is_some());
    }
}

#[path = "report_flows/report_archive_flows.rs"]
mod report_archive_flows;

#[path = "report_flows/report_directory_flows.rs"]
mod report_directory_flows;

#[path = "report_flows/report_directory_filters.rs"]
mod report_directory_filters;

#[path = "report_flows/report_stage6_b6.rs"]
mod report_stage6_b6;
