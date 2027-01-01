use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use uuid::Uuid;

use crate::domains::reports::types::{ReportCheckResponse, ReportListCheckResponse};
use crate::entities::{
    LittlemiceCheck, LittlemiceCheckColumn, LittlemiceCheckModel, PlayerReportCheck,
    PlayerReportCheckColumn, PlayerReportCheckModel, PlayerReportModel,
};
use crate::services::littlemice::{
    STATUS_FAILED_CLIENT_ERROR, STATUS_FAILED_TIMEOUT, STATUS_PASSED, STATUS_PENDING,
};
use crate::services::reports::{DELIVERY_NOT_REQUESTED, ReportError, ReportPlayerRole};

#[derive(Clone, Debug)]
pub struct CheckPresentation {
    pub role: String,
    pub player_uuid: Uuid,
    pub check_id: Option<Uuid>,
    pub delivery_status: String,
    pub failure_reason: Option<String>,
    pub materials_status: String,
    pub materials_error: Option<String>,
    pub littlemice_status: Option<String>,
    pub updated_at: DateTime<Utc>,
    pub ownership_verified: bool,
    pub littlemice: Option<LittlemiceCheckModel>,
}

impl CheckPresentation {
    pub fn list_response(&self) -> ReportListCheckResponse {
        ReportListCheckResponse {
            role: self.role.clone(),
            player_uuid: self.player_uuid.to_string(),
            delivery_status: self.delivery_status.clone(),
            materials_status: self.materials_status.clone(),
            littlemice_status: self.littlemice_status.clone(),
        }
    }

    pub fn detail_response(&self) -> ReportCheckResponse {
        let mut response = ReportCheckResponse {
            role: self.role.clone(),
            player_uuid: self.player_uuid.to_string(),
            check_id: self.check_id.map(|id| id.to_string()),
            delivery_status: self.delivery_status.clone(),
            failure_reason: self.failure_reason.clone(),
            materials_status: self.materials_status.clone(),
            materials_error: self.materials_error.clone(),
            littlemice_status: self.littlemice_status.clone(),
            littlemice_url: None,
            screenshot_url: None,
            screenshot2_url: None,
            log_url: None,
            updated_at: self.updated_at,
        };
        if !self.ownership_verified {
            return response;
        }
        let Some(check_id) = self.check_id else {
            return response;
        };
        let Some(littlemice) = self.littlemice.as_ref() else {
            return response;
        };
        let base = format!("/api/admin/littlemice/checks/{check_id}");
        response.littlemice_url = Some(base.clone());
        response.screenshot_url = littlemice
            .screenshot_s3_key
            .as_ref()
            .map(|_| format!("{base}/screenshot"));
        response.screenshot2_url = littlemice
            .screenshot2_s3_key
            .as_ref()
            .map(|_| format!("{base}/screenshot2"));
        response.log_url = littlemice
            .log_s3_key
            .as_ref()
            .map(|_| format!("{base}/log"));
        response
    }
}

pub async fn load_for_reports(
    db: &DatabaseConnection,
    reports: &[PlayerReportModel],
) -> Result<HashMap<(Uuid, String), CheckPresentation>, ReportError> {
    if reports.is_empty() {
        return Ok(HashMap::new());
    }
    let report_ids = reports.iter().map(|report| report.id).collect::<Vec<_>>();
    let checks = PlayerReportCheck::find()
        .filter(PlayerReportCheckColumn::ReportId.is_in(report_ids.iter().copied()))
        .all(db)
        .await?;
    let check_ids = checks
        .iter()
        .filter_map(|check| check.check_id)
        .collect::<Vec<_>>();
    let littlemice = if check_ids.is_empty() {
        Vec::new()
    } else {
        LittlemiceCheck::find()
            .filter(LittlemiceCheckColumn::Id.is_in(check_ids.iter().copied()))
            .all(db)
            .await?
    };
    let littlemice = littlemice
        .into_iter()
        .map(|item| (item.id, item))
        .collect::<HashMap<_, _>>();

    let mut result = HashMap::new();
    for report in reports {
        for role in [ReportPlayerRole::Reporter, ReportPlayerRole::Reported] {
            let check = checks
                .iter()
                .find(|check| check.report_id == report.id && check.player_role == role.as_str())
                .cloned();
            let littlemice = check
                .as_ref()
                .and_then(|check| check.check_id)
                .and_then(|check_id| littlemice.get(&check_id))
                .cloned();
            let presentation = present(report, role, check, littlemice);
            result.insert((report.id, role.as_str().to_string()), presentation);
        }
    }
    Ok(result)
}

fn present(
    report: &PlayerReportModel,
    role: ReportPlayerRole,
    check: Option<PlayerReportCheckModel>,
    littlemice: Option<LittlemiceCheckModel>,
) -> CheckPresentation {
    let player_uuid = role.player_uuid(report);
    let Some(check) = check else {
        return CheckPresentation {
            role: role.as_str().to_string(),
            player_uuid,
            check_id: None,
            delivery_status: "UNAVAILABLE".to_string(),
            failure_reason: None,
            materials_status: "UNAVAILABLE".to_string(),
            materials_error: Some("Report participant check is missing".to_string()),
            littlemice_status: None,
            updated_at: report.updated_at,
            ownership_verified: false,
            littlemice: None,
        };
    };

    let mut presentation = CheckPresentation {
        role: check.player_role.clone(),
        player_uuid: check.player_uuid,
        check_id: check.check_id,
        delivery_status: check.delivery_status.clone(),
        failure_reason: check.failure_reason.clone(),
        materials_status: "UNAVAILABLE".to_string(),
        materials_error: None,
        littlemice_status: None,
        updated_at: check.updated_at,
        ownership_verified: false,
        littlemice: None,
    };
    if check.player_uuid != player_uuid || check.service_system_name != report.service_system_name {
        presentation.materials_error = Some("Report check ownership mismatch".to_string());
        return presentation;
    }
    let Some(check_id) = check.check_id else {
        if check.delivery_status == DELIVERY_NOT_REQUESTED {
            presentation.materials_status = "NOT_REQUESTED".to_string();
        }
        return presentation;
    };
    let Some(littlemice) = littlemice else {
        presentation.materials_error = Some("LittleMice check not found".to_string());
        return presentation;
    };
    if littlemice.player_uuid != check.player_uuid
        || littlemice.service_system_name != report.service_system_name
    {
        presentation.materials_error =
            Some("LittleMice check belongs to another player or service".to_string());
        return presentation;
    }

    presentation.ownership_verified = true;
    presentation.littlemice_status = Some(littlemice.status.clone());
    presentation.littlemice = Some(littlemice.clone());
    apply_materials_status(&mut presentation, &littlemice);
    let _ = check_id;
    presentation
}

fn apply_materials_status(presentation: &mut CheckPresentation, littlemice: &LittlemiceCheckModel) {
    match littlemice.status.as_str() {
        STATUS_PENDING => presentation.materials_status = "PENDING".to_string(),
        STATUS_PASSED if littlemice.screenshot_s3_key.is_some() => {
            presentation.materials_status = "READY".to_string();
        }
        STATUS_PASSED => {
            presentation.materials_status = "UNAVAILABLE".to_string();
            presentation.materials_error = Some("LittleMice check has no screenshot".to_string());
        }
        STATUS_FAILED_TIMEOUT | STATUS_FAILED_CLIENT_ERROR => {
            presentation.materials_status = "FAILED".to_string();
            presentation.materials_error = littlemice.failure_reason.clone();
        }
        _ => {
            presentation.materials_status = "FAILED".to_string();
            presentation.materials_error =
                Some("LittleMice check did not produce materials".to_string());
        }
    }
}
