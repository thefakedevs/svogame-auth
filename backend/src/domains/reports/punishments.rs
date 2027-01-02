use crate::{
    app::{
        auth::require_service,
        http::{HttpError, HttpResult},
        state::AppStateExtractor,
    },
    entities::report_punishment::{Column as Col, Entity},
    services::audit::write_audit_log,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use sea_orm::{
    ColumnTrait, EntityTrait, QueryFilter, QueryOrder, TransactionTrait, sea_query::Expr,
};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

fn db_error(error: impl std::fmt::Display) -> HttpError {
    tracing::error!("Punishment queue: {error}");
    HttpError::internal_error("Punishment queue unavailable")
}

pub async fn claim(State(state): AppStateExtractor, headers: HeaderMap) -> HttpResult<Response> {
    let state = state.read().await;
    let service = require_service(&headers, &state).await?;
    let cutoff = chrono::Utc::now() - chrono::Duration::seconds(20);
    let Some(job) = Entity::find()
        .filter(Col::ServiceSystemName.eq(&service.system_name))
        .filter(Col::Status.eq("PENDING"))
        .filter(Col::CreatedAt.gt(cutoff))
        .order_by_asc(Col::CreatedAt)
        .one(&state.db)
        .await
        .map_err(db_error)?
    else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    // Never reclaim a delivered job. A lost response could otherwise issue a second warning.
    let result = Entity::update_many()
        .col_expr(Col::Status, Expr::value("CLAIMED"))
        .col_expr(Col::ClaimedAt, Expr::value(chrono::Utc::now()))
        .filter(Col::Id.eq(job.id))
        .filter(Col::Status.eq("PENDING"))
        .filter(Col::CreatedAt.gt(chrono::Utc::now() - chrono::Duration::seconds(20)))
        .exec(&state.db)
        .await
        .map_err(db_error)?;
    if result.rows_affected != 1 {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    Ok(Json(
        json!({"id":job.id,"reportId":job.report_id,"playerUuid":job.player_uuid,
        "action":job.action,"duration":job.duration,"reason":job.reason}),
    )
    .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    status: String,
    punishment_id: Option<String>,
}

pub async fn complete(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<Receipt>,
) -> HttpResult<Json<Value>> {
    let state = state.read().await;
    let service = require_service(&headers, &state).await?;
    match (body.status.as_str(), body.punishment_id.as_deref()) {
        ("APPLIED", Some(value)) if value.parse::<i64>().is_ok_and(|n| n > 0) => (),
        ("REJECTED" | "UNKNOWN", None) => (),
        _ => return Err(HttpError::bad_request("Invalid LibertyBans result")),
    }
    let tx = state.db.begin().await.map_err(db_error)?;
    let changed = Entity::update_many()
        .col_expr(Col::Status, Expr::value(body.status.clone()))
        .col_expr(Col::PunishmentId, Expr::value(body.punishment_id.clone()))
        .col_expr(Col::CompletedAt, Expr::value(chrono::Utc::now()))
        .filter(Col::Id.eq(id))
        .filter(Col::ServiceSystemName.eq(&service.system_name))
        .filter(Col::Status.eq("CLAIMED"))
        .exec(&tx)
        .await
        .map_err(db_error)?;
    let job = Entity::find_by_id(id)
        .filter(Col::ServiceSystemName.eq(&service.system_name))
        .one(&tx)
        .await
        .map_err(db_error)?
        .ok_or_else(|| HttpError::not_found("Unknown job"))?;
    if job.status != body.status || job.punishment_id != body.punishment_id {
        return Err(HttpError::new(StatusCode::CONFLICT, "Unexpected result"));
    }
    let result = json!({"id":id,"reportId":job.report_id,"playerUuid":job.player_uuid,
        "status":job.status,"action":job.action,"punishmentId":job.punishment_id});
    if changed.rows_affected == 1 {
        write_audit_log(
            &tx,
            if job.report_id.is_some() {
                "admin.report.punishment_result"
            } else {
                "admin.user.punishment_result"
            },
            Some(job.actor_id),
            job.report_id.is_none().then_some(job.player_uuid),
            None,
            Some(result.clone()),
        )
        .await
        .map_err(db_error)?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(Json(result))
}
