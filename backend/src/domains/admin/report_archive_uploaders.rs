use axum::Json;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::auth::require_human_superuser;
use crate::app::http::{HttpError, HttpResult};
use crate::app::state::AppStateExtractor;
use crate::services::report_archive_uploaders::{
    self, CreateArchiveUploaderInput, RevokeArchiveUploaderInput, RotateArchiveUploaderInput,
};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateArchiveUploaderRequest {
    pub owner_system_name: String,
    pub description: Option<String>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RotateArchiveUploaderRequest {
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RevokeArchiveUploaderRequest {
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveUploaderResponse {
    pub id: String,
    pub owner_system_name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_by_user_id: String,
    pub rotated_from_id: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub plaintext_token: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/admin/report-archive-uploaders",
    responses(
        (status = 200, description = "Lists scoped archive upload credentials without secrets.", body = [ArchiveUploaderResponse]),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn list_uploaders(
    State(state): AppStateExtractor,
    headers: HeaderMap,
) -> HttpResult<Json<Vec<ArchiveUploaderResponse>>> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    let items = report_archive_uploaders::list_uploaders(&state.db)
        .await
        .map_err(map_error)?;
    Ok(Json(
        items
            .into_iter()
            .map(|item| map_response(item, None))
            .collect(),
    ))
}

#[utoipa::path(
    post,
    path = "/api/admin/report-archive-uploaders",
    request_body = CreateArchiveUploaderRequest,
    responses(
        (status = 200, description = "Creates an upload-only credential bound to an existing owner systemName. Plaintext is returned once.", body = ArchiveUploaderResponse),
        (status = 400, description = "Invalid owner or payload."),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn create_uploader(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Json(body): Json<CreateArchiveUploaderRequest>,
) -> HttpResult<Json<ArchiveUploaderResponse>> {
    let state = state.read().await;
    let admin = require_human_superuser(&headers, &state).await?;
    let created = report_archive_uploaders::create_uploader(
        &state.db,
        &state.config,
        CreateArchiveUploaderInput {
            owner_system_name: body.owner_system_name,
            description: body.description,
            expires_at: body.expires_at,
            actor_user_id: admin.id,
        },
    )
    .await
    .map_err(map_error)?;
    Ok(Json(map_response(
        created.model,
        Some(created.plaintext_token),
    )))
}

#[utoipa::path(
    post,
    path = "/api/admin/report-archive-uploaders/{uploader_id}/rotate",
    params(("uploader_id" = String, Path, description = "Archive uploader UUID.")),
    request_body = RotateArchiveUploaderRequest,
    responses(
        (status = 200, description = "Rotates the upload-only credential while preserving ownerSystemName.", body = ArchiveUploaderResponse),
        (status = 400, description = "Invalid or inactive uploader."),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required"),
        (status = 404, description = "Archive uploader not found")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn rotate_uploader(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(uploader_id): Path<String>,
    Json(body): Json<RotateArchiveUploaderRequest>,
) -> HttpResult<Json<ArchiveUploaderResponse>> {
    let state = state.read().await;
    let admin = require_human_superuser(&headers, &state).await?;
    let rotated = report_archive_uploaders::rotate_uploader(
        &state.db,
        &state.config,
        RotateArchiveUploaderInput {
            uploader_id: parse_uuid(&uploader_id)?,
            expires_at: body.expires_at,
            actor_user_id: admin.id,
            reason: body.reason,
        },
    )
    .await
    .map_err(map_error)?;
    Ok(Json(map_response(
        rotated.model,
        Some(rotated.plaintext_token),
    )))
}

#[utoipa::path(
    post,
    path = "/api/admin/report-archive-uploaders/{uploader_id}/revoke",
    params(("uploader_id" = String, Path, description = "Archive uploader UUID.")),
    request_body = RevokeArchiveUploaderRequest,
    responses(
        (status = 200, description = "Revokes the upload-only credential. Repeated revoke is idempotent.", body = ArchiveUploaderResponse),
        (status = 400, description = "Invalid uploader ID."),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required"),
        (status = 404, description = "Archive uploader not found")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn revoke_uploader(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(uploader_id): Path<String>,
    Json(body): Json<RevokeArchiveUploaderRequest>,
) -> HttpResult<Json<ArchiveUploaderResponse>> {
    let state = state.read().await;
    let admin = require_human_superuser(&headers, &state).await?;
    let revoked = report_archive_uploaders::revoke_uploader(
        &state.db,
        RevokeArchiveUploaderInput {
            uploader_id: parse_uuid(&uploader_id)?,
            actor_user_id: admin.id,
            reason: body.reason,
        },
    )
    .await
    .map_err(map_error)?;
    Ok(Json(map_response(revoked, None)))
}

fn map_response(
    model: crate::entities::ReportArchiveUploaderModel,
    plaintext_token: Option<String>,
) -> ArchiveUploaderResponse {
    ArchiveUploaderResponse {
        id: model.id.to_string(),
        owner_system_name: model.owner_system_name,
        description: model.description,
        is_active: model.is_active,
        expires_at: model.expires_at,
        last_used_at: model.last_used_at,
        created_by_user_id: model.created_by_user_id.to_string(),
        rotated_from_id: model.rotated_from_id.map(|id| id.to_string()),
        created_at: model.created_at,
        updated_at: model.updated_at,
        plaintext_token,
    }
}

fn parse_uuid(value: &str) -> HttpResult<Uuid> {
    Uuid::parse_str(value).map_err(|_| HttpError::bad_request("Invalid archive uploader ID"))
}

fn map_error(error: anyhow::Error) -> HttpError {
    let message = error.to_string();
    if message.to_lowercase().contains("not found") {
        HttpError::not_found(message)
    } else {
        HttpError::bad_request(message)
    }
}
