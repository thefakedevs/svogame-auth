use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::entities::{PlayerReportCheckModel, PlayerReportModel};
use crate::services::reports::ReportBundle;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateReportRequest {
    pub report_id: String,
    pub match_id: String,
    pub reporter: ReportPlayerRequest,
    pub reported: ReportPlayerRequest,
    pub map: String,
    pub mode: String,
    pub reason: String,
    pub submitted_at: DateTime<Utc>,
    pub record_tick: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReportPlayerRequest {
    pub uuid: String,
    pub name: String,
    pub team: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateDeliveryRequest {
    pub status: String,
    pub check_id: Option<String>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateArchiveRequest {
    pub status: String,
    pub error: Option<String>,
    pub storage_key: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateRecordTickRequest {
    pub record_tick: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportPlayerResponse {
    pub uuid: String,
    pub name: String,
    pub team: String,
    pub role: String,
    pub site_account_id: Option<String>,
    pub avatar_url: Option<String>,
}

impl ReportPlayerResponse {
    pub fn reporter(report: &PlayerReportModel) -> Self {
        Self {
            uuid: report.reporter_uuid.to_string(),
            name: report.reporter_name.clone(),
            team: report.reporter_team.clone(),
            role: "reporter".to_string(),
            site_account_id: None,
            avatar_url: None,
        }
    }

    pub fn reported(report: &PlayerReportModel) -> Self {
        Self {
            uuid: report.reported_uuid.to_string(),
            name: report.reported_name.clone(),
            team: report.reported_team.clone(),
            role: "reported".to_string(),
            site_account_id: None,
            avatar_url: None,
        }
    }

    pub fn apply_site_account(
        &mut self,
        account: Option<&crate::services::site_accounts::SiteAccount>,
    ) {
        self.site_account_id = account.map(|account| account.id.to_string());
        self.avatar_url = account.and_then(|account| account.avatar_url.clone());
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportCheckDeliveryResponse {
    pub role: String,
    pub player_uuid: String,
    pub check_id: Option<String>,
    pub delivery_status: String,
    pub failure_reason: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl From<PlayerReportCheckModel> for ReportCheckDeliveryResponse {
    fn from(check: PlayerReportCheckModel) -> Self {
        Self {
            role: check.player_role,
            player_uuid: check.player_uuid.to_string(),
            check_id: check.check_id.map(|id| id.to_string()),
            delivery_status: check.delivery_status,
            failure_reason: check.failure_reason,
            updated_at: check.updated_at,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportArchiveResponse {
    pub status: String,
    pub ready: bool,
    pub error: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl From<&PlayerReportModel> for ReportArchiveResponse {
    fn from(report: &PlayerReportModel) -> Self {
        let ready = crate::services::reports::archive_binding_confirmed(report);
        let error = if report.archive_status == "READY" && !ready && report.archive_error.is_none()
        {
            Some("Archive binding is not confirmed".to_string())
        } else {
            report.archive_error.clone()
        };
        Self {
            status: report.archive_status.clone(),
            ready,
            error,
            updated_at: report.archive_updated_at,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportSavedResponse {
    pub id: String,
    pub match_id: String,
    pub submitted_at: DateTime<Utc>,
    pub record_tick: Option<i64>,
    pub archive_status: String,
    pub checks: Vec<ReportCheckDeliveryResponse>,
}

impl From<ReportBundle> for ReportSavedResponse {
    fn from(bundle: ReportBundle) -> Self {
        Self {
            id: bundle.report.id.to_string(),
            match_id: bundle.report.match_id.to_string(),
            submitted_at: bundle.report.submitted_at,
            record_tick: bundle.report.record_tick,
            archive_status: bundle.report.archive_status.clone(),
            checks: bundle.checks.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportRecordTickResponse {
    pub report_id: String,
    pub record_tick: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportCheckResponse {
    pub role: String,
    pub player_uuid: String,
    pub check_id: Option<String>,
    pub delivery_status: String,
    pub failure_reason: Option<String>,
    pub materials_status: String,
    pub materials_error: Option<String>,
    pub littlemice_status: Option<String>,
    pub littlemice_url: Option<String>,
    pub screenshot_url: Option<String>,
    pub screenshot2_url: Option<String>,
    pub log_url: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportResponse {
    pub review_status: String,
    pub id: String,
    pub match_id: String,
    pub submitted_at: DateTime<Utc>,
    pub record_tick: Option<i64>,
    pub map: String,
    pub mode: String,
    pub reason: String,
    pub reporter: ReportPlayerResponse,
    pub reported: ReportPlayerResponse,
    pub checks: Vec<ReportCheckResponse>,
    pub archive: ReportArchiveResponse,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportListCheckResponse {
    pub role: String,
    pub player_uuid: String,
    pub delivery_status: String,
    pub materials_status: String,
    pub littlemice_status: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportListArchiveResponse {
    pub status: String,
    pub ready: bool,
    pub size_bytes: Option<i64>,
}

impl From<&PlayerReportModel> for ReportListArchiveResponse {
    fn from(report: &PlayerReportModel) -> Self {
        Self {
            status: report.archive_status.clone(),
            ready: crate::services::reports::archive_binding_confirmed(report),
            size_bytes: report.archive_size_bytes,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportNavigationResponse {
    pub previous_id: Option<String>,
    pub next_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportListItemResponse {
    pub review_status: String,
    pub id: String,
    pub match_id: String,
    pub submitted_at: DateTime<Utc>,
    pub map: String,
    pub mode: String,
    pub reason: String,
    pub reporter: ReportPlayerResponse,
    pub reported: ReportPlayerResponse,
    pub archive_status: String,
    pub archive: ReportListArchiveResponse,
    pub checks: Vec<ReportListCheckResponse>,
}

impl From<PlayerReportModel> for ReportListItemResponse {
    fn from(report: PlayerReportModel) -> Self {
        Self {
            id: report.id.to_string(),
            match_id: report.match_id.to_string(),
            submitted_at: report.submitted_at,
            map: report.map_name.clone(),
            mode: report.mode_name.clone(),
            review_status: report.review_status.clone(),
            reason: report.reason.clone(),
            reporter: ReportPlayerResponse::reporter(&report),
            reported: ReportPlayerResponse::reported(&report),
            archive_status: report.archive_status.clone(),
            archive: ReportListArchiveResponse::from(&report),
            checks: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportListResponse {
    pub items: Vec<ReportListItemResponse>,
    pub total: u64,
    pub page: u64,
    pub per_page: u64,
    pub total_pages: u64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportHistoryItem {
    pub source: String,
    pub id: String,
    pub match_id: String,
    pub submitted_at: DateTime<Utc>,
    pub map: String,
    pub mode: String,
    pub reason: String,
    pub role: String,
    pub other_player_uuid: String,
    pub other_player_name: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SiteRestrictionHistoryItem {
    pub source: String,
    pub restriction_key: String,
    pub state: String,
    pub reason: Option<String>,
    pub granted_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub revocation_reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibertyBansHistoryItem {
    pub source: String,
    pub id: String,
    pub punishment_type: String,
    pub state: String,
    pub reason: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl From<crate::services::libertybans::LibertyBansPunishment> for LibertyBansHistoryItem {
    fn from(punishment: crate::services::libertybans::LibertyBansPunishment) -> Self {
        Self {
            source: "libertybans".to_string(),
            id: punishment.id,
            punishment_type: punishment.punishment_type,
            state: punishment.state,
            reason: punishment.reason,
            created_at: punishment.created_at,
            expires_at: punishment.expires_at,
            revoked_at: punishment.revoked_at,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportHistorySource {
    pub status: String,
    pub items: Vec<ReportHistoryItem>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SiteHistorySource {
    pub status: String,
    pub items: Vec<SiteRestrictionHistoryItem>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibertyBansHistorySource {
    pub status: String,
    pub items: Vec<LibertyBansHistoryItem>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlayerHistoryResponse {
    pub player: ReportPlayerResponse,
    pub reports: ReportHistorySource,
    pub site: SiteHistorySource,
    pub libertybans: LibertyBansHistorySource,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportHistoryResponse {
    pub report_id: String,
    pub reporter: PlayerHistoryResponse,
    pub reported: PlayerHistoryResponse,
}
