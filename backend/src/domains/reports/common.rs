use axum::http::StatusCode;
use uuid::Uuid;

use crate::app::http::{HttpError, HttpResult};
use crate::services::reports::ReportError;

pub fn parse_canonical_uuid(value: &str, field: &str) -> HttpResult<Uuid> {
    let parsed =
        Uuid::parse_str(value).map_err(|_| HttpError::bad_request(format!("Invalid {field}")))?;
    if value != parsed.to_string() {
        return Err(HttpError::bad_request(format!(
            "{field} must be a canonical lowercase UUID"
        )));
    }
    Ok(parsed)
}

pub fn required_text(value: &str, field: &str, max_bytes: usize) -> HttpResult<String> {
    let normalized = value.trim();
    if normalized.is_empty() {
        return Err(HttpError::bad_request(format!("{field} is required")));
    }
    if normalized.len() > max_bytes {
        return Err(HttpError::bad_request(format!(
            "{field} exceeds the {max_bytes}-byte limit"
        )));
    }
    Ok(normalized.to_string())
}

pub fn optional_text(value: Option<String>, max_bytes: usize) -> HttpResult<Option<String>> {
    value
        .map(|value| {
            let normalized = value.trim();
            if normalized.len() > max_bytes {
                Err(HttpError::bad_request(format!(
                    "Text exceeds the {max_bytes}-byte limit"
                )))
            } else if normalized.is_empty() {
                Ok(None)
            } else {
                Ok(Some(normalized.to_string()))
            }
        })
        .unwrap_or(Ok(None))
}

pub fn map_report_error(error: ReportError) -> HttpError {
    match error {
        ReportError::NotFound(message) => HttpError::not_found(message),
        ReportError::Forbidden(message) => HttpError::forbidden(message),
        ReportError::BadRequest(message) => HttpError::bad_request(message),
        ReportError::Conflict(message) => HttpError::new(StatusCode::CONFLICT, message),
        ReportError::Internal(message) => {
            tracing::error!(error = %message, "Report operation failed");
            HttpError::internal_error("Internal report operation error")
        }
        ReportError::PayloadTooLarge(message) => {
            HttpError::new(StatusCode::PAYLOAD_TOO_LARGE, message)
        }
        ReportError::Timeout(message) => HttpError::new(StatusCode::REQUEST_TIMEOUT, message),
        ReportError::UnsupportedMediaType(message) => {
            HttpError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, message)
        }
        ReportError::Storage(message) => {
            tracing::error!(error = %message, "Report archive storage operation failed");
            HttpError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "Archive storage is unavailable",
            )
        }
        ReportError::Database(error) => {
            tracing::error!(error = ?error, "Report database operation failed");
            HttpError::internal_error("Database error")
        }
    }
}
