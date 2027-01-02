pub mod common;
mod punishments;
pub mod handlers;
pub mod types;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{post, put};

use crate::services::report_archives::ARCHIVE_MAX_BODY_BYTES;

pub fn router() -> Router<crate::app::state::SharedAppState> {
    Router::new()
        .route("/api/reports/punishments/claim", post(punishments::claim))
        .route("/api/reports/punishments/{id}/result", put(punishments::complete))
        .route("/api/reports", post(handlers::create_report))
        .route(
            "/api/reports/{report_id}/checks/{role}/delivery",
            put(handlers::update_delivery),
        )
        .route(
            "/api/reports/{report_id}/record-tick",
            put(handlers::update_record_tick),
        )
        .route(
            "/api/reports/{report_id}/archive",
            put(handlers::update_archive),
        )
        .route(
            "/api/reports/{report_id}/archive/content",
            put(handlers::upload_archive),
        )
        .layer(DefaultBodyLimit::max(ARCHIVE_MAX_BODY_BYTES))
}
