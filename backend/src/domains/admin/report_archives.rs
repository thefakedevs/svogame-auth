use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use tokio_util::io::ReaderStream;

use crate::app::auth::require_human_superuser;
use crate::app::http::{HttpError, HttpResult};
use crate::app::state::AppStateExtractor;
use crate::domains::reports::common::parse_canonical_uuid;
use crate::services::report_archives;
use crate::services::reports::ReportError;

#[utoipa::path(
    get,
    path = "/api/admin/reports/{report_id}/archive",
    params(
        ("report_id" = String, Path, description = "Canonical report UUID.")
    ),
    responses(
        (status = 200, description = "Confirmed Flashback ZIP attachment."),
        (status = 400, description = "Invalid report UUID."),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required"),
        (status = 404, description = "Report or confirmed archive object not found."),
        (status = 409, description = "Archive is not confirmed READY or object size differs from the binding.")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn download_archive(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(report_id): Path<String>,
) -> HttpResult<Response> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    let report_id = parse_canonical_uuid(&report_id, "reportId")?;
    let report = report_archives::confirmed_archive(&state.db, report_id)
        .await
        .map_err(|error| match error {
            ReportError::Conflict(message) => HttpError::new(StatusCode::CONFLICT, message),
            other => crate::domains::reports::common::map_report_error(other),
        })?;
    let key = report
        .archive_s3_key
        .as_deref()
        .ok_or_else(|| HttpError::new(StatusCode::CONFLICT, "Archive is not confirmed READY"))?;
    let expected_size = report
        .archive_size_bytes
        .ok_or_else(|| HttpError::new(StatusCode::CONFLICT, "Archive is not confirmed READY"))?;
    let s3 = state.s3.clone();
    let bucket = state.config.s3.bucket.clone();
    drop(state);

    let object = s3
        .get_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map_err(|error| {
            if report_archives::is_missing_object_error(&error) {
                HttpError::not_found("Archive object not found")
            } else {
                HttpError::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Archive storage is unavailable",
                )
            }
        })?;
    if object
        .content_length()
        .is_some_and(|size| size != expected_size)
    {
        return Err(HttpError::new(
            StatusCode::CONFLICT,
            "Archive object size does not match the confirmed binding",
        ));
    }

    let disposition =
        HeaderValue::from_str(&format!("attachment; filename=\"report-{report_id}.zip\""))
            .map_err(|_| HttpError::internal_error("Invalid archive response header"))?;
    let content_length = HeaderValue::from_str(&expected_size.to_string())
        .map_err(|_| HttpError::internal_error("Invalid archive response header"))?;
    let stream = ReaderStream::new(object.body.into_async_read());
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::CONTENT_LENGTH, content_length)
        .body(Body::from_stream(stream))
        .map_err(|_| HttpError::internal_error("Invalid archive response"))
}
