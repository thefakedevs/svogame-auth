use crate::entities::report_punishment as job;
use crate::{
    app::{
        auth::require_human_superuser,
        http::{HttpError, HttpResult},
        state::AppStateExtractor,
    },
    entities::{
        PlayerReport, PlayerReportColumn as Col, ServiceToken, ServiceTokenColumn, User, UserColumn,
    },
    services::audit::write_audit_log,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use sea_orm::{ActiveModelTrait, QueryOrder, Set};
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
    if jobs(&tx, id)
        .await?
        .iter()
        .any(|j| matches!(j.current_status(), "PENDING" | "CLAIMED"))
    {
        return Err(HttpError::new(
            StatusCode::CONFLICT,
            "Дождитесь результата выдачи наказания",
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
    role: Option<String>,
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
    let target = match body.role.as_deref() {
        Some("REPORTER") => report.reporter_uuid,
        Some("REPORTED") => report.reported_uuid,
        _ => return Err(HttpError::bad_request("Некорректный участник")),
    };
    validate_punishment(&body)?;
    // Serialize submissions and report decisions on the same row, including across backend replicas.
    let tx = state.db.begin().await.map_err(db_error)?;
    let locked = PlayerReport::update_many()
        .col_expr(Col::UpdatedAt, Expr::value(chrono::Utc::now()))
        .filter(Col::Id.eq(id))
        .filter(Col::ReviewStatus.eq("PENDING"))
        .exec(&tx)
        .await
        .map_err(db_error)?;
    if locked.rows_affected != 1 {
        return Err(HttpError::new(StatusCode::CONFLICT, "Репорт уже закрыт"));
    }
    for previous in jobs(&tx, id).await? {
        if previous.player_uuid == target
            && previous.action == body.action
            && !matches!(previous.current_status(), "REJECTED" | "EXPIRED")
        {
            return Err(HttpError::new(
                StatusCode::CONFLICT,
                "Наказание уже запрошено. Проверьте историю LibertyBans.",
            ));
        }
    }
    let info = enqueue(
        &tx,
        actor.id,
        target,
        Some(id),
        report.service_system_name,
        body,
    )
    .await?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(info))
}

async fn jobs(db: &impl sea_orm::ConnectionTrait, id: Uuid) -> HttpResult<Vec<job::Model>> {
    job::Entity::find()
        .filter(job::Column::ReportId.eq(id))
        .order_by_desc(job::Column::CreatedAt)
        .all(db)
        .await
        .map_err(db_error)
}

fn presentation(job: &job::Model) -> Value {
    json!({"id":job.id,"reportId":job.report_id,"playerUuid":job.player_uuid,
        "action":job.action,"duration":job.duration,"status":job.current_status(),"punishmentId":job.punishment_id})
}

pub async fn history(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> HttpResult<Json<Vec<Value>>> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    Ok(Json(
        jobs(&state.db, id)
            .await?
            .iter()
            .map(presentation)
            .collect(),
    ))
}

fn validate_punishment(body: &Punishment) -> HttpResult<()> {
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
    Ok(())
}

async fn enqueue(
    tx: &sea_orm::DatabaseTransaction,
    actor: Uuid,
    target: Uuid,
    report_id: Option<Uuid>,
    service: String,
    body: Punishment,
) -> HttpResult<Value> {
    let reason = body.reason.trim();
    let queued = job::ActiveModel {
        id: Set(Uuid::new_v4()),
        report_id: Set(report_id),
        actor_id: Set(actor),
        player_uuid: Set(target),
        service_system_name: Set(service),
        action: Set(body.action),
        duration: Set(body.duration),
        reason: Set(reason.to_string()),
        status: Set("PENDING".into()),
        created_at: Set(chrono::Utc::now()),
        ..Default::default()
    }
    .insert(tx)
    .await
    .map_err(db_error)?;
    let info = presentation(&queued);
    write_audit_log(
        tx,
        if report_id.is_some() {
            "admin.report.punishment_requested"
        } else {
            "admin.user.punishment_requested"
        },
        Some(actor),
        report_id.is_none().then_some(target),
        Some(reason.to_string()),
        Some(info.clone()),
    )
    .await
    .map_err(db_error)?;
    Ok(info)
}

pub async fn player_history(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> HttpResult<Json<crate::domains::reports::types::LibertyBansHistorySource>> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    User::find_by_id(id)
        .one(&state.db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| HttpError::not_found("Игрок не найден"))?;
    let provider = state.libertybans.clone();
    drop(state);
    Ok(Json(
        super::reports::load_libertybans_history(provider.as_ref(), id).await,
    ))
}

async fn recent_direct(
    db: &impl sea_orm::ConnectionTrait,
    id: Uuid,
) -> HttpResult<Vec<job::Model>> {
    job::Entity::find()
        .filter(job::Column::PlayerUuid.eq(id))
        .filter(job::Column::ReportId.is_null())
        .filter(job::Column::CreatedAt.gt(chrono::Utc::now() - chrono::Duration::minutes(5)))
        .order_by_desc(job::Column::CreatedAt)
        .all(db)
        .await
        .map_err(db_error)
}

pub async fn player_jobs(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> HttpResult<Json<Vec<Value>>> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    Ok(Json(
        recent_direct(&state.db, id)
            .await?
            .iter()
            .map(presentation)
            .collect(),
    ))
}

pub async fn punish_player(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<Punishment>,
) -> HttpResult<Json<Value>> {
    let state = state.read().await;
    let actor = require_human_superuser(&headers, &state).await?;
    validate_punishment(&body)?;
    let unavailable = || {
        HttpError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "Не настроена служба Velocity для выдачи наказаний",
        )
    };
    let service = state
        .config
        .velocity_service_name
        .as_ref()
        .ok_or_else(unavailable)?;
    ServiceToken::find()
        .filter(ServiceTokenColumn::SystemName.eq(service))
        .filter(ServiceTokenColumn::IsActive.eq(true))
        .one(&state.db)
        .await
        .map_err(db_error)?
        .filter(|s| s.expires_at.is_none_or(|t| t > chrono::Utc::now()))
        .ok_or_else(unavailable)?;
    let tx = state.db.begin().await.map_err(db_error)?;
    // Lock the player row before checking concurrent submissions, including on SQLite.
    let locked = User::update_many()
        .col_expr(
            UserColumn::AuthEpoch,
            Expr::col(UserColumn::AuthEpoch).into(),
        )
        .filter(UserColumn::Id.eq(id))
        .exec(&tx)
        .await
        .map_err(db_error)?;
    if locked.rows_affected != 1 {
        return Err(HttpError::not_found("Игрок не найден"));
    }
    for previous in recent_direct(&tx, id).await? {
        if previous.action == body.action
            && (matches!(previous.current_status(), "PENDING" | "CLAIMED" | "UNKNOWN")
                || (previous.current_status() == "APPLIED"
                    && previous
                        .completed_at
                        .is_some_and(|t| t > chrono::Utc::now() - chrono::Duration::seconds(10))))
        {
            return Err(HttpError::new(
                StatusCode::CONFLICT,
                "Наказание уже запрошено. Проверьте историю LibertyBans.",
            ));
        }
    }
    let info = enqueue(&tx, actor.id, id, None, service.clone(), body).await?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(info))
}
