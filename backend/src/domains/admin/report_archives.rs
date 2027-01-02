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

pub async fn download_match(Path(id): Path<uuid::Uuid>) -> HttpResult<Response> {
    stream_replay(&format!("matches/{id}"), &format!("match-{id}"), None).await
}

async fn stream_replay(path: &str, filename: &str, expected: Option<i64>) -> HttpResult<Response> {
    let unavailable =
        || HttpError::new(StatusCode::SERVICE_UNAVAILABLE, "Сервер реплеев недоступен");
    let origin = std::env::var("REPLAY_ORIGIN").map_err(|_| unavailable())?;
    let token = std::env::var("REPLAY_TOKEN").map_err(|_| unavailable())?;
    let mut url = reqwest::Url::parse(&origin).map_err(|_| unavailable())?;
    if token.len() < 32
        || !(url.scheme() == "https"
            || (url.scheme() == "http" && matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))))
    {
        return Err(unavailable());
    }
    url.set_path(path);
    let mut builder = reqwest::Client::builder().no_proxy();
    let ca_cert = std::env::var("REPLAY_CA_CERT")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if let Some(path) = ca_cert {
        let pem = std::fs::read(path).map_err(|_| unavailable())?;
        let cert = reqwest::Certificate::from_pem(&pem).map_err(|_| unavailable())?;
        builder = builder.add_root_certificate(cert);
    } else if url.scheme() == "https"
        && let Some(ip) = url
            .host_str()
            .and_then(|host| host.parse::<std::net::Ipv4Addr>().ok())
    {
        // Connect directly to the configured IP while verifying the wildcard certificate.
        const TLS_HOST: &str = "game.svocraft.xyz";
        let address =
            std::net::SocketAddr::from((ip, url.port_or_known_default().ok_or_else(unavailable)?));
        url.set_host(Some(TLS_HOST)).map_err(|_| unavailable())?;
        builder = builder.resolve(TLS_HOST, address);
    }
    let response = builder
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(5))
        .read_timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|_| unavailable())?
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|_| unavailable())?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(HttpError::not_found(
            "Запись ещё сохраняется или недоступна",
        ));
    }
    let size = response
        .content_length()
        .filter(|n| *n > 0)
        .ok_or_else(unavailable)?;
    if response.status() != StatusCode::OK
        || expected.is_some_and(|n| n as u64 != size)
        || response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            != Some("application/zip")
    {
        return Err(unavailable());
    }
    Response::builder()
        .header(header::CONTENT_TYPE, "application/zip")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}.zip\""),
        )
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::CONTENT_LENGTH, size)
        .body(Body::from_stream(response.bytes_stream()))
        .map_err(|_| unavailable())
}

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
    let recording = report.recording_id;
    let s3 = state.s3.clone();
    let bucket = state.config.s3.bucket.clone();
    drop(state);

    if let Some(recording) = recording {
        let path = format!("reports/{recording}/{report_id}");
        if let Ok(response) =
            stream_replay(&path, &format!("report-{report_id}"), Some(expected_size)).await
        {
            return Ok(response);
        }
    }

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
