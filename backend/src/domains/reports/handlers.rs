use axum::Json;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};

use crate::app::auth::{require_archive_owner, require_service};
use crate::app::http::{HttpError, HttpResult};
use crate::app::state::AppStateExtractor;
use crate::domains::reports::common::{
    map_report_error, optional_text, parse_canonical_uuid, required_text,
};
use crate::domains::reports::types::{
    CreateReportRequest, ReportArchiveResponse, ReportCheckDeliveryResponse,
    ReportRecordTickResponse, ReportSavedResponse, UpdateArchiveRequest, UpdateDeliveryRequest,
    UpdateRecordTickRequest,
};
use crate::services::report_archives::{self, ArchiveUploadMetadata};
use crate::services::reports::{
    self, CreateReportInput, ReportPlayerInput, ReportPlayerRole, UpdateArchiveInput,
    UpdateDeliveryInput,
};

#[utoipa::path(
    post,
    path = "/api/reports",
    request_body = CreateReportRequest,
    responses(
        (status = 200, description = "Report saved or an identical delivery returned the existing report.", body = ReportSavedResponse),
        (status = 400, description = "Invalid report data."),
        (status = 401, description = "Missing or invalid bearer token."),
        (status = 403, description = "Service token required or report belongs to another service."),
        (status = 409, description = "Report ID already exists with different immutable data.")
    ),
    security(("bearer_auth" = [])),
    tag = "reports"
)]
pub async fn create_report(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Json(body): Json<CreateReportRequest>,
) -> HttpResult<Json<ReportSavedResponse>> {
    let state = state.read().await;
    let service = require_service(&headers, &state).await?;
    let reporter = parse_player(body.reporter)?;
    let reported = parse_player(body.reported)?;
    let input = CreateReportInput {
        id: parse_canonical_uuid(&body.report_id, "reportId")?,
        match_id: parse_canonical_uuid(&body.match_id, "matchId")?,
        reporter,
        reported,
        map_name: required_text(&body.map, "map", 128)?,
        mode_name: required_text(&body.mode, "mode", 128)?,
        reason: required_text(&body.reason, "reason", 4000)?,
        submitted_at: body.submitted_at,
        record_tick: body.record_tick,
    };
    let (saved, created) = reports::create_report(&state.db, &service, input)
        .await
        .map_err(map_report_error)?;
    if created && let Some(token) = state.config.discord.bot_token.clone() {
        let config = state.config.discord.clone();
        let report = saved.report.clone();
        let url = format!("{}/admin/reports/{}", state.config.metrics.public_base_url.trim_end_matches('/'), report.id);
        tokio::spawn(async move {
            let channel = std::env::var("REPORT_DISCORD_CHANNEL_ID").unwrap_or_else(|_| "1588637308528099368".into());
            if channel.is_empty() { return; }
            let nonce = format!("r{}", &report.id.simple().to_string()[..24]);
            let description = format!("**{} → {}**\n**Причина**\n{}", report.reporter_name, report.reported_name, report.reason);
            let embed = serde_json::json!({"title":"Новый репорт", "url":url, "color": 0xf59e0b,
                "description":description.chars().take(4096).collect::<String>()});
            for delay in [0, 3, 15] {
                tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
                if crate::services::discord::send_channel_embeds_idempotent(&config, &token, &channel,
                    vec![embed.clone()], &nonce, ("Открыть на сайте", &url)).await.is_ok() { return; }
            }
            tracing::warn!(report_id = %report.id, "Discord report notification failed");
        });
    }
    Ok(Json(saved.into()))
}

#[utoipa::path(
    put,
    path = "/api/reports/{report_id}/checks/{role}/delivery",
    params(
        ("report_id" = String, Path, description = "Canonical report UUID."),
        ("role" = String, Path, description = "reporter or reported.")
    ),
    request_body = UpdateDeliveryRequest,
    responses(
        (status = 200, description = "Delivery result saved or an identical retry returned it.", body = ReportCheckDeliveryResponse),
        (status = 400, description = "Invalid status, role, UUID, or checkId rule."),
        (status = 401, description = "Missing or invalid bearer token."),
        (status = 403, description = "Service token cannot access this report or player material."),
        (status = 404, description = "Report not found."),
        (status = 409, description = "A different or late delivery result was already recorded.")
    ),
    security(("bearer_auth" = [])),
    tag = "reports"
)]
pub async fn update_delivery(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path((report_id, role)): Path<(String, String)>,
    Json(body): Json<UpdateDeliveryRequest>,
) -> HttpResult<Json<ReportCheckDeliveryResponse>> {
    let state = state.read().await;
    let service = require_service(&headers, &state).await?;
    let report_id = parse_canonical_uuid(&report_id, "reportId")?;
    let role = role.parse::<ReportPlayerRole>().map_err(map_report_error)?;
    let check_id = body
        .check_id
        .as_deref()
        .map(|value| parse_canonical_uuid(value, "checkId"))
        .transpose()?;
    let input = UpdateDeliveryInput {
        status: required_text(&body.status, "status", 64)?,
        check_id,
        failure_reason: optional_text(body.failure_reason, 4000)?,
    };
    let updated = reports::update_delivery(&state.db, &service, report_id, role, input)
        .await
        .map_err(map_report_error)?;
    Ok(Json(updated.into()))
}

#[utoipa::path(
    put,
    path = "/api/reports/{report_id}/record-tick",
    params(
        ("report_id" = String, Path, description = "Canonical report UUID.")
    ),
    request_body = UpdateRecordTickRequest,
    responses(
        (status = 200, description = "The first available record tick saved or an identical retry returned it.", body = ReportRecordTickResponse),
        (status = 400, description = "Invalid report UUID or negative tick."),
        (status = 401, description = "Missing or invalid bearer token."),
        (status = 403, description = "Service token cannot access this report."),
        (status = 404, description = "Report not found."),
        (status = 409, description = "A different record tick was already recorded.")
    ),
    security(("bearer_auth" = [])),
    tag = "reports"
)]
pub async fn update_record_tick(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(report_id): Path<String>,
    Json(body): Json<UpdateRecordTickRequest>,
) -> HttpResult<Json<ReportRecordTickResponse>> {
    let state = state.read().await;
    let service = require_service(&headers, &state).await?;
    let report_id = parse_canonical_uuid(&report_id, "reportId")?;
    let updated = reports::update_record_tick(&state.db, &service, report_id, body.record_tick)
        .await
        .map_err(map_report_error)?;
    Ok(Json(ReportRecordTickResponse {
        report_id: report_id.to_string(),
        record_tick: body.record_tick,
        updated_at: updated.report.updated_at,
    }))
}

#[utoipa::path(
    put,
    path = "/api/reports/{report_id}/archive/content",
    params(
        ("report_id" = String, Path, description = "Canonical report UUID.")
    ),
    request_body(
        content_type = "application/zip",
        description = "Flashback ZIP with X-Match-Id, X-Recording-Id, X-Record-Tick, X-Archive-Sha256 and exact Content-Length headers."
    ),
    responses(
        (status = 200, description = "ZIP validated, stored and atomically confirmed READY.", body = ReportArchiveResponse),
        (status = 400, description = "Invalid headers, length, hash, or Flashback ZIP."),
        (status = 401, description = "Missing or invalid bearer token."),
        (status = 403, description = "Service token cannot access this report."),
        (status = 404, description = "Report not found."),
        (status = 408, description = "Upload timeout."),
        (status = 409, description = "Conflicting identifiers, content, legacy binding, or race."),
        (status = 413, description = "ZIP or uncompressed data exceeds limits."),
        (status = 415, description = "Content-Type must be application/zip.")
    ),
    security(("bearer_auth" = [])),
    tag = "reports"
)]
pub async fn upload_archive(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(report_id): Path<String>,
    body: Body,
) -> HttpResult<Json<ReportArchiveResponse>> {
    let state = state.read().await;
    let owner_system_name = require_archive_owner(&headers, &state).await?;
    let metadata = parse_archive_metadata(&headers, &report_id)?;
    let db = state.db.clone();
    let s3 = state.s3.clone();
    let config = state.config.clone();
    drop(state);
    let updated =
        report_archives::upload_archive(&db, &s3, &config, &owner_system_name, metadata, body)
            .await
            .map_err(map_report_error)?;
    Ok(Json(ReportArchiveResponse::from(&updated.report)))
}

#[utoipa::path(
    put,
    path = "/api/reports/{report_id}/archive",
    params(
        ("report_id" = String, Path, description = "Canonical report UUID.")
    ),
    request_body = UpdateArchiveRequest,
    responses(
        (status = 200, description = "Processing, FAILED, or UNAVAILABLE state saved with a null storageKey.", body = ReportArchiveResponse),
        (status = 400, description = "READY, PENDING, a non-null storageKey, or another invalid state."),
        (status = 401, description = "Missing or invalid bearer token."),
        (status = 403, description = "Service token cannot access this report."),
        (status = 404, description = "Report not found."),
        (status = 409, description = "A confirmed READY archive cannot be rolled back.")
    ),
    security(("bearer_auth" = [])),
    tag = "reports"
)]
pub async fn update_archive(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(report_id): Path<String>,
    Json(body): Json<UpdateArchiveRequest>,
) -> HttpResult<Json<ReportArchiveResponse>> {
    let state = state.read().await;
    let owner_system_name = require_archive_owner(&headers, &state).await?;
    let report_id = parse_canonical_uuid(&report_id, "reportId")?;
    let input = UpdateArchiveInput {
        status: required_text(&body.status, "status", 64)?,
        error: optional_text(body.error, 4000)?,
        storage_key: optional_text(body.storage_key, 2048)?,
    };
    let updated = reports::update_archive(&state.db, &owner_system_name, report_id, input)
        .await
        .map_err(map_report_error)?;
    Ok(Json(ReportArchiveResponse::from(&updated.report)))
}

fn parse_archive_metadata(
    headers: &HeaderMap,
    report_id: &str,
) -> HttpResult<ArchiveUploadMetadata> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(';').next().unwrap_or_default().trim());
    if content_type != Some("application/zip") {
        return Err(HttpError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Content-Type must be application/zip",
        ));
    }
    let content_length = required_header(headers, "Content-Length")?
        .parse::<u64>()
        .map_err(|_| HttpError::bad_request("Invalid Content-Length"))?;
    let tick = required_header(headers, "X-Record-Tick")?;
    if tick.is_empty() || !tick.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(HttpError::bad_request("Invalid X-Record-Tick"));
    }
    Ok(ArchiveUploadMetadata {
        report_id: parse_canonical_uuid(report_id, "reportId")?,
        match_id: parse_canonical_uuid(required_header(headers, "X-Match-Id")?, "X-Match-Id")?,
        recording_id: parse_canonical_uuid(
            required_header(headers, "X-Recording-Id")?,
            "X-Recording-Id",
        )?,
        record_tick: tick
            .parse::<i64>()
            .map_err(|_| HttpError::bad_request("Invalid X-Record-Tick"))?,
        sha256: required_header(headers, "X-Archive-Sha256")?.to_string(),
        content_length,
    })
}

fn required_header<'a>(headers: &'a HeaderMap, name: &str) -> HttpResult<&'a str> {
    headers
        .get(name)
        .ok_or_else(|| HttpError::bad_request(format!("Missing {name} header")))?
        .to_str()
        .map_err(|_| HttpError::bad_request(format!("Invalid {name} header")))
}

fn parse_player(
    body: crate::domains::reports::types::ReportPlayerRequest,
) -> HttpResult<ReportPlayerInput> {
    Ok(ReportPlayerInput {
        uuid: parse_canonical_uuid(&body.uuid, "player UUID")?,
        name: required_text(&body.name, "player name", 64)?,
        team: required_text(&body.team, "player team", 64)?,
    })
}
