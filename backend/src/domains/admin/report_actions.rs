use crate::{
    app::{
        auth::require_human_superuser,
        http::{HttpError, HttpResult},
        state::AppStateExtractor,
    },
    entities::{PlayerReport, PlayerReportColumn as Col},
    services::audit::write_audit_log,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, TransactionTrait, sea_query::Expr};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

fn db_error(error: impl std::fmt::Display) -> HttpError {
    tracing::error!("Report action failed: {error}");
    HttpError::internal_error("Не удалось сохранить действие")
}

#[derive(Deserialize)]
pub struct Decision {
    status: String,
}

pub async fn decide(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<Decision>,
) -> HttpResult<Json<Value>> {
    let state = state.read().await;
    let actor = require_human_superuser(&headers, &state).await?;
    if !matches!(body.status.as_str(), "REVIEWED" | "REJECTED") {
        return Err(HttpError::bad_request("Некорректный статус"));
    }
    let tx = state.db.begin().await.map_err(db_error)?;
    let result = PlayerReport::update_many()
        .col_expr(Col::ReviewStatus, Expr::value(body.status.clone()))
        .col_expr(Col::UpdatedAt, Expr::value(chrono::Utc::now()))
        .filter(Col::Id.eq(id))
        .filter(Col::ReviewStatus.eq("PENDING"))
        .exec(&tx)
        .await
        .map_err(db_error)?;
    if result.rows_affected != 1 {
        return Err(HttpError::new(
            StatusCode::CONFLICT,
            "Репорт уже закрыт или удалён",
        ));
    }
    let info = json!({"reportId": id, "reviewStatus": body.status});
    write_audit_log(
        &tx,
        "admin.report.decision",
        Some(actor.id),
        None,
        None,
        Some(info.clone()),
    )
    .await
    .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(info))
}

#[derive(Deserialize)]
pub struct Punishment {
    role: String,
    action: String,
    duration: String,
    reason: String,
}

pub async fn punish(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<Punishment>,
) -> HttpResult<Json<Value>> {
    let state = state.read().await;
    let actor = require_human_superuser(&headers, &state).await?;
    let report = PlayerReport::find_by_id(id)
        .one(&state.db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| HttpError::not_found("Репорт не найден"))?;
    if report.review_status != "PENDING" {
        return Err(HttpError::new(StatusCode::CONFLICT, "Репорт уже закрыт"));
    }
    let target = match body.role.as_str() {
        "REPORTER" => report.reporter_uuid,
        "REPORTED" => report.reported_uuid,
        _ => return Err(HttpError::bad_request("Некорректный участник")),
    };
    let reason = body.reason.trim();
    if !matches!(body.action.as_str(), "warn" | "ban" | "mute")
        || !matches!(
            body.duration.as_str(),
            "1h" | "1d" | "7d" | "30d" | "permanent"
        )
        || reason.is_empty()
        || reason.chars().count() > 200
        || reason.chars().any(char::is_control)
    {
        return Err(HttpError::bad_request(
            "Проверьте наказание, срок и причину",
        ));
    }
    let duration = if body.duration == "permanent" {
        String::new()
    } else {
        format!("{} ", body.duration)
    };
    let command = format!(
        "libertybans {} {target} {duration}[Репорт {}] {reason}",
        body.action,
        &id.simple().to_string()[..8]
    );
    let unavailable = || {
        HttpError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "Консоль Velocity не настроена",
        )
    };
    let url = std::env::var("VELOCITY_COMMAND_URL").map_err(|_| unavailable())?;
    let key = std::env::var("VELOCITY_COMMAND_TOKEN").map_err(|_| unavailable())?;
    if !url.starts_with("https://") || key.is_empty() {
        return Err(unavailable());
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| unavailable())?;
    let info =
        json!({"reportId":id, "playerUuid":target, "action":body.action, "duration":body.duration});
    write_audit_log(
        &state.db,
        "admin.report.punishment_requested",
        Some(actor.id),
        None,
        Some(reason.to_string()),
        Some(info),
    )
    .await
    .map_err(db_error)?;
    drop(state);
    let response = client
        .post(url)
        .bearer_auth(key)
        .header("Accept", "application/json")
        .json(&json!({"command":command}))
        .send()
        .await;
    if !matches!(response, Ok(r) if r.status() == StatusCode::NO_CONTENT) {
        return Err(HttpError::new(
            StatusCode::BAD_GATEWAY,
            "Нет подтверждения от панели. Проверьте историю перед повтором.",
        ));
    }
    Ok(Json(json!({"sent":true})))
}
