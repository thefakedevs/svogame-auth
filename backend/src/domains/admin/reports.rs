use std::collections::{BTreeMap, HashMap};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::app::auth::require_human_superuser;
use crate::app::http::HttpResult;
use crate::app::state::{AppState, AppStateExtractor};
use crate::domains::admin::report_checks::{self, CheckPresentation};
use crate::domains::reports::common::{map_report_error, parse_canonical_uuid};
use crate::domains::reports::types::{
    LibertyBansHistorySource, PlayerHistoryResponse, ReportArchiveResponse, ReportHistoryItem,
    ReportHistoryResponse, ReportHistorySource, ReportListResponse, ReportNavigationResponse,
    ReportPlayerResponse, ReportResponse, SiteHistorySource, SiteRestrictionHistoryItem,
};
use crate::entities::{
    AuditLog, AuditLogColumn, PlayerReport, PlayerReportColumn, PlayerReportModel,
};
use crate::services::audit::{
    ACTION_ADMIN_USER_RESTRICTION_GRANTED, ACTION_ADMIN_USER_RESTRICTION_REVOKED,
};
use crate::services::libertybans::{LibertyBansError, LibertyBansHistoryProvider};
use crate::services::reports::{self, ReportBundle, ReportError, ReportPlayerRole};
use crate::services::restrictions;
use crate::services::site_accounts::{SiteAccount, SiteAccountError, SiteAccountResolver};

const DEFAULT_PAGE: u64 = 1;
const DEFAULT_PER_PAGE: u64 = 20;
const MAX_PER_PAGE: u64 = 100;
const ROLES: [ReportPlayerRole; 2] = [ReportPlayerRole::Reporter, ReportPlayerRole::Reported];

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
pub struct ListReportsQuery {
    pub page: Option<u64>,
    pub per_page: Option<u64>,
    pub q: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub sort: Option<String>,
    pub materials: Option<String>,
    pub archive_status: Option<String>,
}

impl ListReportsQuery {
    fn filter(&self) -> Result<reports::ReportListFilter, ReportError> {
        reports::ReportListFilter::parse(
            self.q.as_deref(),
            self.from.as_deref(),
            self.to.as_deref(),
            self.sort.as_deref(),
            self.materials.as_deref(),
            self.archive_status.as_deref(),
        )
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
pub struct NavigationReportsQuery {
    pub q: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub sort: Option<String>,
    pub materials: Option<String>,
    pub archive_status: Option<String>,
}

impl NavigationReportsQuery {
    fn filter(&self) -> Result<reports::ReportListFilter, ReportError> {
        reports::ReportListFilter::parse(
            self.q.as_deref(),
            self.from.as_deref(),
            self.to.as_deref(),
            self.sort.as_deref(),
            self.materials.as_deref(),
            self.archive_status.as_deref(),
        )
    }
}

#[utoipa::path(
    get,
    path = "/api/admin/reports",
    params(ListReportsQuery),
    responses(
        (status = 200, description = "Lists player reports with batch-loaded compact checks for a human superuser.", body = ReportListResponse),
        (status = 400, description = "Invalid filter values."),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn list_reports(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Query(query): Query<ListReportsQuery>,
) -> HttpResult<Json<ReportListResponse>> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    let page = query.page.unwrap_or(DEFAULT_PAGE).max(1);
    let per_page = query
        .per_page
        .unwrap_or(DEFAULT_PER_PAGE)
        .clamp(1, MAX_PER_PAGE);
    let filter = query.filter().map_err(map_report_error)?;
    let result = reports::list_reports(&state.db, page, per_page, &filter)
        .await
        .map_err(map_report_error)?;
    let presentations = report_checks::load_for_reports(&state.db, &result.items)
        .await
        .map_err(map_report_error)?;
    let accounts = load_accounts_or_empty(&state, &result.items).await;
    let items = result
        .items
        .into_iter()
        .map(|report| {
            let mut item =
                crate::domains::reports::types::ReportListItemResponse::from(report.clone());
            apply_report_accounts(&report, &mut item.reporter, &mut item.reported, &accounts);
            item.checks = ROLES
                .iter()
                .map(|role| {
                    presentation(&presentations, report.id, *role)
                        .expect("presentation generated for every report role")
                        .list_response()
                })
                .collect();
            item
        })
        .collect();
    let total_pages = if result.total == 0 {
        0
    } else {
        result.total.div_ceil(per_page)
    };
    Ok(Json(ReportListResponse {
        items,
        total: result.total,
        page,
        per_page,
        total_pages,
    }))
}

#[utoipa::path(
    get,
    path = "/api/admin/reports/{report_id}",
    params(
        ("report_id" = String, Path, description = "Canonical report UUID.")
    ),
    responses(
        (status = 200, description = "Report with independently verified LittleMice materials and resolved site accounts.", body = ReportResponse),
        (status = 400, description = "Invalid report UUID."),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required"),
        (status = 404, description = "Report not found")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn get_report(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(report_id): Path<String>,
) -> HttpResult<Json<ReportResponse>> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    let report_id = parse_canonical_uuid(&report_id, "reportId")?;
    let bundle = reports::get_report_bundle(&state.db, report_id)
        .await
        .map_err(map_report_error)?;
    let response = map_report_response(&state, bundle)
        .await
        .map_err(map_report_error)?;
    Ok(Json(response))
}

#[utoipa::path(
    get,
    path = "/api/admin/reports/{report_id}/navigation",
    params(
        ("report_id" = String, Path, description = "Canonical report UUID."),
        NavigationReportsQuery
    ),
    responses(
        (status = 200, description = "Previous and next report IDs in the same filtered order.", body = ReportNavigationResponse),
        (status = 400, description = "Invalid report UUID or filter values."),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required"),
        (status = 404, description = "Report not found")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn get_report_navigation(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(report_id): Path<String>,
    Query(query): Query<NavigationReportsQuery>,
) -> HttpResult<Json<ReportNavigationResponse>> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    let report_id = parse_canonical_uuid(&report_id, "reportId")?;
    let filter = query.filter().map_err(map_report_error)?;
    let navigation = reports::navigate_report(&state.db, report_id, &filter)
        .await
        .map_err(map_report_error)?;
    Ok(Json(ReportNavigationResponse {
        previous_id: navigation.previous_id.map(|id| id.to_string()),
        next_id: navigation.next_id.map(|id| id.to_string()),
    }))
}

#[utoipa::path(
    get,
    path = "/api/admin/reports/{report_id}/history",
    params(
        ("report_id" = String, Path, description = "Canonical report UUID; this report is excluded from prior history.")
    ),
    responses(
        (status = 200, description = "Independent report, resolved site restriction, and LibertyBans history for both participants.", body = ReportHistoryResponse),
        (status = 400, description = "Invalid report UUID."),
        (status = 401, description = "Unauthorized"),
        (status = 403, description = "Human superuser required"),
        (status = 404, description = "Report not found")
    ),
    security(("bearer_auth" = [])),
    tag = "admin"
)]
pub async fn get_report_history(
    State(state): AppStateExtractor,
    headers: HeaderMap,
    Path(report_id): Path<String>,
) -> HttpResult<Json<ReportHistoryResponse>> {
    let state = state.read().await;
    require_human_superuser(&headers, &state).await?;
    let report_id = parse_canonical_uuid(&report_id, "reportId")?;
    let bundle = reports::get_report_bundle(&state.db, report_id)
        .await
        .map_err(map_report_error)?;
    let db = state.db.clone();
    let libertybans = state.libertybans.clone();
    let site_accounts = state.site_accounts.clone();
    drop(state);

    let (reporter, reported) = tokio::join!(
        build_player_history(
            &db,
            libertybans.as_ref(),
            site_accounts.as_ref(),
            &bundle.report,
            ReportPlayerRole::Reporter,
        ),
        build_player_history(
            &db,
            libertybans.as_ref(),
            site_accounts.as_ref(),
            &bundle.report,
            ReportPlayerRole::Reported,
        ),
    );
    Ok(Json(ReportHistoryResponse {
        report_id: report_id.to_string(),
        reporter,
        reported,
    }))
}

async fn map_report_response(
    state: &AppState,
    bundle: ReportBundle,
) -> Result<ReportResponse, ReportError> {
    let report = bundle.report;
    let mut presentations =
        report_checks::load_for_reports(&state.db, std::slice::from_ref(&report)).await?;
    let accounts = load_accounts_or_empty(state, std::slice::from_ref(&report)).await;
    let mut reporter = ReportPlayerResponse::reporter(&report);
    let mut reported = ReportPlayerResponse::reported(&report);
    apply_report_accounts(&report, &mut reporter, &mut reported, &accounts);
    let checks = ROLES
        .iter()
        .map(|role| {
            presentations
                .remove(&(report.id, role.as_str().to_string()))
                .expect("presentation generated for every report role")
                .detail_response()
        })
        .collect();

    Ok(ReportResponse {
        review_status: report.review_status.clone(),
        id: report.id.to_string(),
        match_id: report.match_id.to_string(),
        submitted_at: report.submitted_at,
        record_tick: report.record_tick,
        map: report.map_name.clone(),
        mode: report.mode_name.clone(),
        reason: report.reason.clone(),
        reporter,
        reported,
        checks,
        archive: ReportArchiveResponse::from(&report),
        created_at: report.created_at,
        updated_at: report.updated_at,
    })
}

fn presentation(
    presentations: &HashMap<(Uuid, String), CheckPresentation>,
    report_id: Uuid,
    role: ReportPlayerRole,
) -> Option<&CheckPresentation> {
    presentations.get(&(report_id, role.as_str().to_string()))
}

async fn load_accounts_or_empty(
    state: &AppState,
    reports: &[PlayerReportModel],
) -> HashMap<Uuid, SiteAccount> {
    let player_uuids = reports
        .iter()
        .flat_map(|report| [report.reporter_uuid, report.reported_uuid])
        .collect::<Vec<_>>();
    match state
        .site_accounts
        .resolve_many(&state.db, &player_uuids)
        .await
    {
        Ok(accounts) => accounts,
        Err(error) => {
            tracing::warn!(
                ?error,
                "Site account resolution failed; profile fields stay null"
            );
            HashMap::new()
        }
    }
}

fn apply_report_accounts(
    report: &PlayerReportModel,
    reporter: &mut ReportPlayerResponse,
    reported: &mut ReportPlayerResponse,
    accounts: &HashMap<Uuid, SiteAccount>,
) {
    reporter.apply_site_account(accounts.get(&report.reporter_uuid));
    reported.apply_site_account(accounts.get(&report.reported_uuid));
}

async fn build_player_history(
    db: &DatabaseConnection,
    libertybans: &dyn LibertyBansHistoryProvider,
    site_accounts: &dyn SiteAccountResolver,
    report: &PlayerReportModel,
    role: ReportPlayerRole,
) -> PlayerHistoryResponse {
    let player_uuid = role.player_uuid(report);
    let mut player = match role {
        ReportPlayerRole::Reporter => ReportPlayerResponse::reporter(report),
        ReportPlayerRole::Reported => ReportPlayerResponse::reported(report),
    };
    let (account, site) = resolve_site_history(db, site_accounts, player_uuid).await;
    player.apply_site_account(account.as_ref());
    let (report_items, libertybans) = tokio::join!(
        load_report_history(db, report, role),
        load_libertybans_history(libertybans, player_uuid),
    );
    let reports = match report_items {
        Ok(items) => ReportHistorySource {
            status: "ok".to_string(),
            items,
            message: None,
        },
        Err(error) => {
            tracing::warn!(?error, "Report history failed");
            ReportHistorySource {
                status: "unavailable".to_string(),
                items: Vec::new(),
                message: Some("Report history is temporarily unavailable".to_string()),
            }
        }
    };
    PlayerHistoryResponse {
        player,
        reports,
        site,
        libertybans,
    }
}

async fn resolve_site_history(
    db: &DatabaseConnection,
    resolver: &dyn SiteAccountResolver,
    player_uuid: Uuid,
) -> (Option<SiteAccount>, SiteHistorySource) {
    match resolver.resolve_many(db, &[player_uuid]).await {
        Ok(accounts) => {
            let Some(account) = accounts.get(&player_uuid).cloned() else {
                return (
                    None,
                    site_source(
                        "unavailable",
                        Vec::new(),
                        "Site account could not be resolved for this player UUID",
                    ),
                );
            };
            match load_site_history(db, account.id).await {
                Ok(items) => (
                    Some(account),
                    site_source("ok", items, "Site restriction history loaded"),
                ),
                Err(error) => {
                    tracing::warn!(?error, "Site restriction history failed");
                    (
                        Some(account),
                        site_source(
                            "unavailable",
                            Vec::new(),
                            "Site restriction history is temporarily unavailable",
                        ),
                    )
                }
            }
        }
        Err(SiteAccountError::Unconfigured) => (
            None,
            site_source(
                "unconfigured",
                Vec::new(),
                "Site account mapping is not configured",
            ),
        ),
        Err(SiteAccountError::Unavailable) => (
            None,
            site_source(
                "unavailable",
                Vec::new(),
                "Site account resolver is temporarily unavailable",
            ),
        ),
    }
}

fn site_source(
    status: &str,
    items: Vec<SiteRestrictionHistoryItem>,
    message: &str,
) -> SiteHistorySource {
    SiteHistorySource {
        status: status.to_string(),
        items,
        message: Some(message.to_string()),
    }
}

async fn load_report_history(
    db: &DatabaseConnection,
    current: &PlayerReportModel,
    role: ReportPlayerRole,
) -> Result<Vec<ReportHistoryItem>, ReportError> {
    let player_uuid = role.player_uuid(current);
    let participant_filter = Condition::any()
        .add(PlayerReportColumn::ReporterUuid.eq(player_uuid))
        .add(PlayerReportColumn::ReportedUuid.eq(player_uuid));
    let reports = PlayerReport::find()
        .filter(PlayerReportColumn::Id.ne(current.id))
        .filter(participant_filter)
        .order_by_desc(PlayerReportColumn::SubmittedAt)
        .order_by_desc(PlayerReportColumn::Id)
        .limit(100)
        .all(db)
        .await?;

    Ok(reports
        .into_iter()
        .map(|report| {
            let is_reporter = report.reporter_uuid == player_uuid;
            ReportHistoryItem {
                source: "report".to_string(),
                id: report.id.to_string(),
                match_id: report.match_id.to_string(),
                submitted_at: report.submitted_at,
                map: report.map_name,
                mode: report.mode_name,
                reason: report.reason,
                role: if is_reporter { "reporter" } else { "reported" }.to_string(),
                other_player_uuid: if is_reporter {
                    report.reported_uuid.to_string()
                } else {
                    report.reporter_uuid.to_string()
                },
                other_player_name: if is_reporter {
                    report.reported_name
                } else {
                    report.reporter_name
                },
            }
        })
        .collect())
}

async fn load_site_history(
    db: &DatabaseConnection,
    site_account_id: Uuid,
) -> Result<Vec<SiteRestrictionHistoryItem>, ReportError> {
    let active = restrictions::list_user_restrictions(db, site_account_id)
        .await
        .map_err(|error| ReportError::Internal(error.to_string()))?;
    let mut items = BTreeMap::new();
    for restriction in active {
        items.insert(
            restriction.restriction_key.clone(),
            SiteRestrictionHistoryItem {
                source: "site".to_string(),
                restriction_key: restriction.restriction_key,
                state: "active".to_string(),
                reason: restriction.reason,
                granted_at: Some(restriction.created_at),
                revoked_at: None,
                revocation_reason: None,
            },
        );
    }

    let audit_filter = Condition::any()
        .add(AuditLogColumn::Action.eq(ACTION_ADMIN_USER_RESTRICTION_GRANTED))
        .add(AuditLogColumn::Action.eq(ACTION_ADMIN_USER_RESTRICTION_REVOKED));
    let events = AuditLog::find()
        .filter(AuditLogColumn::TargetUserId.eq(site_account_id))
        .filter(audit_filter)
        .order_by_asc(AuditLogColumn::CreatedAt)
        .order_by_asc(AuditLogColumn::Id)
        .all(db)
        .await?;
    for event in events {
        let Some(restriction_key) = event
            .metadata
            .as_deref()
            .and_then(|metadata| serde_json::from_str::<serde_json::Value>(metadata).ok())
            .and_then(|metadata| {
                metadata
                    .get("restrictionKey")
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
            })
        else {
            continue;
        };
        let entry =
            items
                .entry(restriction_key.clone())
                .or_insert_with(|| SiteRestrictionHistoryItem {
                    source: "site".to_string(),
                    restriction_key,
                    state: "unknown".to_string(),
                    reason: None,
                    granted_at: None,
                    revoked_at: None,
                    revocation_reason: None,
                });
        match event.action.as_str() {
            ACTION_ADMIN_USER_RESTRICTION_GRANTED => {
                entry.granted_at = Some(event.created_at);
                if entry.state != "active" {
                    entry.reason = event.reason;
                }
            }
            ACTION_ADMIN_USER_RESTRICTION_REVOKED => {
                entry.revoked_at = Some(event.created_at);
                entry.revocation_reason = event.reason;
                if entry.state != "active" {
                    entry.state = "revoked".to_string();
                }
            }
            _ => {}
        }
    }
    Ok(items.into_values().collect())
}

pub(crate) async fn load_libertybans_history(
    provider: &dyn LibertyBansHistoryProvider,
    player_uuid: Uuid,
) -> LibertyBansHistorySource {
    match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        provider.history(player_uuid),
    )
    .await
    {
        Ok(Ok(items)) => LibertyBansHistorySource {
            status: "ok".to_string(),
            items: items.into_iter().map(Into::into).collect(),
            message: None,
        },
        Ok(Err(LibertyBansError::Unconfigured)) => LibertyBansHistorySource {
            status: "unconfigured".to_string(),
            items: Vec::new(),
            message: Some(
                "LibertyBans provider is not configured; verify the installed version and schema before enabling it".to_string(),
            ),
        },
        Ok(Err(LibertyBansError::Unavailable)) | Err(_) => LibertyBansHistorySource {
            status: "unavailable".to_string(),
            items: Vec::new(),
            message: Some("LibertyBans history is temporarily unavailable".to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::config::DatabaseConfig;
    use crate::services::db::connect_db;
    use crate::services::libertybans::LibertyBansPunishment;
    use crate::services::site_accounts::UnconfiguredSiteAccountResolver;

    struct AvailableLibertyBans;

    #[async_trait::async_trait]
    impl LibertyBansHistoryProvider for AvailableLibertyBans {
        async fn history(
            &self,
            _player_uuid: Uuid,
        ) -> Result<Vec<LibertyBansPunishment>, LibertyBansError> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn report_history_failure_preserves_other_sources() {
        let db = connect_db(&DatabaseConfig {
            db_url: "sqlite::memory:".to_string(),
        })
        .await
        .expect("in-memory SQLite");
        let now = chrono::Utc::now();
        let report = PlayerReportModel {
            id: Uuid::new_v4(),
            match_id: Uuid::new_v4(),
            reporter_uuid: Uuid::new_v4(),
            reporter_name: "Reporter".to_string(),
            reporter_team: "red".to_string(),
            reported_uuid: Uuid::new_v4(),
            reported_name: "Reported".to_string(),
            reported_team: "blue".to_string(),
            map_name: "map".to_string(),
            mode_name: "mode".to_string(),
            reason: "reason".to_string(),
            submitted_at: now,
            record_tick: Some(1),
            service_token_id: Uuid::new_v4(),
            service_system_name: "service".to_string(),
            recording_id: None,
            review_status: "PENDING".to_string(),
            archive_status: "PENDING".to_string(),
            archive_error: None,
            archive_s3_key: None,
            archive_sha256: None,
            archive_size_bytes: None,
            archive_confirmed_at: None,
            archive_updated_at: now,
            created_at: now,
            updated_at: now,
        };

        let response = build_player_history(
            &db,
            &AvailableLibertyBans,
            &UnconfiguredSiteAccountResolver,
            &report,
            ReportPlayerRole::Reporter,
        )
        .await;
        assert_eq!(response.reports.status, "unavailable");
        assert!(response.reports.items.is_empty());
        assert!(response.reports.message.is_some());
        assert_eq!(response.site.status, "unconfigured");
        assert_eq!(response.libertybans.status, "ok");
        assert!(response.libertybans.items.is_empty());
    }
}
