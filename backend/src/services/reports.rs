use chrono::{DateTime, Utc};
use sea_orm::sea_query::{Expr, ExprTrait, Func, LikeExpr, OnConflict, SimpleExpr};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, Condition, ConnectionTrait, DatabaseBackend,
    DatabaseConnection, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    TransactionTrait, TryInsert, TryInsertResult,
};
use uuid::Uuid;

use crate::entities::{
    LittlemiceCheck, PlayerReport, PlayerReportActiveModel, PlayerReportCheck,
    PlayerReportCheckActiveModel, PlayerReportCheckColumn, PlayerReportCheckModel,
    PlayerReportColumn, PlayerReportModel,
};
use crate::services::service_tokens::AuthenticatedServiceToken;

pub const ROLE_REPORTER: &str = "reporter";
pub const ROLE_REPORTED: &str = "reported";
pub const DELIVERY_NOT_REQUESTED: &str = "NOT_REQUESTED";
pub const ARCHIVE_PENDING: &str = "PENDING";
pub const ARCHIVE_PROCESSING: &str = "PROCESSING";
pub const ARCHIVE_READY: &str = "READY";
pub const ARCHIVE_FAILED: &str = "FAILED";
pub const ARCHIVE_UNAVAILABLE: &str = "UNAVAILABLE";

pub fn archive_binding_confirmed(report: &PlayerReportModel) -> bool {
    report.archive_status == ARCHIVE_READY
        && report.recording_id.is_some()
        && report.archive_s3_key.is_some()
        && report.archive_sha256.is_some()
        && report.archive_size_bytes.is_some()
        && report.archive_confirmed_at.is_some()
}

const DELIVERY_STATUSES: [&str; 14] = [
    "ACCEPTED",
    "BUSY",
    "INVALID_PLAYER",
    "PLAYER_NOT_FOUND",
    "NOT_CONFIGURED",
    "BACKEND_ERROR",
    "INVALID_RESPONSE",
    "SEND_FAILED",
    "PLAYER_LEFT",
    "SHUTTING_DOWN",
    "TIMEOUT",
    "CONTROLLER_ERROR",
    "CONTROLLER_ABSENT",
    "PROTOCOL_ERROR",
];
const STATUSES_WITHOUT_CHECK_ID: [&str; 5] = [
    "BUSY",
    "INVALID_PLAYER",
    "PLAYER_NOT_FOUND",
    "NOT_CONFIGURED",
    "CONTROLLER_ABSENT",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportPlayerInput {
    pub uuid: Uuid,
    pub name: String,
    pub team: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateReportInput {
    pub id: Uuid,
    pub match_id: Uuid,
    pub reporter: ReportPlayerInput,
    pub reported: ReportPlayerInput,
    pub map_name: String,
    pub mode_name: String,
    pub reason: String,
    pub submitted_at: DateTime<Utc>,
    pub record_tick: Option<i64>,
}

impl CreateReportInput {
    fn from_model(model: &PlayerReportModel) -> Self {
        Self {
            id: model.id,
            match_id: model.match_id,
            reporter: ReportPlayerInput {
                uuid: model.reporter_uuid,
                name: model.reporter_name.clone(),
                team: model.reporter_team.clone(),
            },
            reported: ReportPlayerInput {
                uuid: model.reported_uuid,
                name: model.reported_name.clone(),
                team: model.reported_team.clone(),
            },
            map_name: model.map_name.clone(),
            mode_name: model.mode_name.clone(),
            reason: model.reason.clone(),
            submitted_at: model.submitted_at,
            record_tick: model.record_tick,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateDeliveryInput {
    pub status: String,
    pub check_id: Option<Uuid>,
    pub failure_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateArchiveInput {
    pub status: String,
    pub error: Option<String>,
    pub storage_key: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ReportBundle {
    pub report: PlayerReportModel,
    pub checks: Vec<PlayerReportCheckModel>,
}

#[derive(Clone, Debug)]
pub struct ReportListResult {
    pub items: Vec<PlayerReportModel>,
    pub total: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportSort {
    #[default]
    Desc,
    Asc,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportMaterialsFilter {
    #[default]
    All,
    Ready,
    Partial,
    Unavailable,
}

#[derive(Clone, Debug, Default)]
pub struct ReportListFilter {
    pub q: Option<String>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub sort: ReportSort,
    pub materials: ReportMaterialsFilter,
    pub archive_status: Option<String>,
}

impl ReportListFilter {
    pub fn parse(
        q: Option<&str>,
        from: Option<&str>,
        to: Option<&str>,
        sort: Option<&str>,
        materials: Option<&str>,
        archive_status: Option<&str>,
    ) -> Result<Self, ReportError> {
        let q = q
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if q.as_ref().is_some_and(|value| value.chars().count() > 128) {
            return Err(ReportError::BadRequest(
                "q must contain at most 128 characters".to_string(),
            ));
        }
        let from = from.map(parse_report_date).transpose()?;
        let to = to.map(parse_report_date).transpose()?;
        if from
            .as_ref()
            .zip(to.as_ref())
            .is_some_and(|(from, to)| from >= to)
        {
            return Err(ReportError::BadRequest(
                "from must be earlier than to".to_string(),
            ));
        }
        let sort = match sort {
            None | Some("desc") => ReportSort::Desc,
            Some("asc") => ReportSort::Asc,
            Some(_) => {
                return Err(ReportError::BadRequest(
                    "sort must be desc or asc".to_string(),
                ));
            }
        };
        let materials = match materials {
            None | Some("all") => ReportMaterialsFilter::All,
            Some("ready") => ReportMaterialsFilter::Ready,
            Some("partial") => ReportMaterialsFilter::Partial,
            Some("unavailable") => ReportMaterialsFilter::Unavailable,
            Some(_) => {
                return Err(ReportError::BadRequest(
                    "materials must be all, ready, partial, or unavailable".to_string(),
                ));
            }
        };
        let archive_status = archive_status
            .map(|value| {
                if [
                    ARCHIVE_PENDING,
                    ARCHIVE_PROCESSING,
                    ARCHIVE_READY,
                    ARCHIVE_FAILED,
                    ARCHIVE_UNAVAILABLE,
                ]
                .contains(&value)
                {
                    Ok(value.to_string())
                } else {
                    Err(ReportError::BadRequest(
                        "Unsupported archiveStatus".to_string(),
                    ))
                }
            })
            .transpose()?;
        Ok(Self {
            q,
            from,
            to,
            sort,
            materials,
            archive_status,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct ReportNavigationResult {
    pub previous_id: Option<Uuid>,
    pub next_id: Option<Uuid>,
}

fn parse_report_date(value: &str) -> Result<DateTime<Utc>, ReportError> {
    DateTime::parse_from_rfc3339(value)
        .map(|value| value.with_timezone(&Utc))
        .map_err(|_| ReportError::BadRequest("Invalid RFC 3339 date".to_string()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportPlayerRole {
    Reporter,
    Reported,
}

impl ReportPlayerRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reporter => ROLE_REPORTER,
            Self::Reported => ROLE_REPORTED,
        }
    }

    pub fn player_uuid(self, report: &PlayerReportModel) -> Uuid {
        match self {
            Self::Reporter => report.reporter_uuid,
            Self::Reported => report.reported_uuid,
        }
    }
}

impl std::str::FromStr for ReportPlayerRole {
    type Err = ReportError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            ROLE_REPORTER => Ok(Self::Reporter),
            ROLE_REPORTED => Ok(Self::Reported),
            _ => Err(ReportError::BadRequest(
                "Role must be reporter or reported".to_string(),
            )),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("not_found: {0}")]
    NotFound(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("bad_request: {0}")]
    BadRequest(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("internal: {0}")]
    Internal(String),
    #[error("payload too large: {0}")]
    PayloadTooLarge(String),
    #[error("timeout: {0}")]
    Timeout(String),
    #[error("unsupported media type: {0}")]
    UnsupportedMediaType(String),
    #[error("storage unavailable: {0}")]
    Storage(String),
    #[error("database error")]
    Database(#[from] DbErr),
}

pub async fn create_report(
    db: &DatabaseConnection,
    service: &AuthenticatedServiceToken,
    input: CreateReportInput,
) -> Result<(ReportBundle, bool), ReportError> {
    validate_create_input(&input)?;
    let now = Utc::now();
    let tx = db.begin().await?;
    let insert = PlayerReport::insert(PlayerReportActiveModel {
        id: Set(input.id),
        match_id: Set(input.match_id),
        reporter_uuid: Set(input.reporter.uuid),
        reporter_name: Set(input.reporter.name.clone()),
        reporter_team: Set(input.reporter.team.clone()),
        reported_uuid: Set(input.reported.uuid),
        reported_name: Set(input.reported.name.clone()),
        reported_team: Set(input.reported.team.clone()),
        map_name: Set(input.map_name.clone()),
        mode_name: Set(input.mode_name.clone()),
        reason: Set(input.reason.clone()),
        submitted_at: Set(input.submitted_at),
        record_tick: Set(input.record_tick),
        service_token_id: Set(service.id),
        service_system_name: Set(service.system_name.clone()),
        recording_id: Set(None),
        review_status: Set("PENDING".into()),
        archive_status: Set(ARCHIVE_PENDING.to_string()),
        archive_error: Set(None),
        archive_s3_key: Set(None),
        archive_sha256: Set(None),
        archive_size_bytes: Set(None),
        archive_confirmed_at: Set(None),
        archive_updated_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
    })
    .on_conflict(
        OnConflict::column(PlayerReportColumn::Id)
            .do_nothing()
            .to_owned(),
    );
    let inserted = TryInsert::from_insert(insert)
        .exec_without_returning(&tx)
        .await?;

    let created = matches!(inserted, TryInsertResult::Inserted(rows) if rows == 1);
    if created {
        for role in [ReportPlayerRole::Reporter, ReportPlayerRole::Reported] {
            let player_uuid = match role {
                ReportPlayerRole::Reporter => input.reporter.uuid,
                ReportPlayerRole::Reported => input.reported.uuid,
            };
            PlayerReportCheckActiveModel {
                id: Set(Uuid::new_v4()),
                report_id: Set(input.id),
                player_role: Set(role.as_str().to_string()),
                player_uuid: Set(player_uuid),
                check_id: Set(None),
                delivery_status: Set(DELIVERY_NOT_REQUESTED.to_string()),
                failure_reason: Set(None),
                service_token_id: Set(service.id),
                service_system_name: Set(service.system_name.clone()),
                created_at: Set(now),
                updated_at: Set(now),
            }
            .insert(&tx)
            .await?;
        }
    }
    tx.commit().await?;

    let bundle = get_report_bundle(db, input.id).await?;
    ensure_service_access(&bundle.report, service)?;
    if !create_input_matches(&bundle.report, &input) {
        return Err(ReportError::Conflict(
            "Report ID already exists with different immutable data".to_string(),
        ));
    }
    Ok((bundle, created))
}

pub async fn get_report_bundle(
    db: &DatabaseConnection,
    report_id: Uuid,
) -> Result<ReportBundle, ReportError> {
    let report = PlayerReport::find_by_id(report_id)
        .one(db)
        .await?
        .ok_or_else(|| ReportError::NotFound("Report not found".to_string()))?;
    let checks = PlayerReportCheck::find()
        .filter(PlayerReportCheckColumn::ReportId.eq(report_id))
        .all(db)
        .await?;
    Ok(ReportBundle { report, checks })
}

pub async fn list_reports(
    db: &DatabaseConnection,
    page: u64,
    per_page: u64,
    filter: &ReportListFilter,
) -> Result<ReportListResult, ReportError> {
    let paginator = order_reports(
        filtered_reports_query(filter, db.get_database_backend()),
        filter.sort,
    )
    .paginate(db, per_page);
    let total = paginator.num_items().await?;
    let items = paginator.fetch_page(page.saturating_sub(1)).await?;
    Ok(ReportListResult { items, total })
}

fn filtered_reports_query(
    filter: &ReportListFilter,
    backend: DatabaseBackend,
) -> sea_orm::Select<PlayerReport> {
    let mut query = PlayerReport::find();
    if let Some(q) = filter.q.as_deref() {
        let pattern = report_like_pattern(q);
        let id_pattern = report_like_pattern(
            &q.chars()
                .filter(|character| *character != '-')
                .collect::<String>(),
        );
        let id_expression = match backend {
            DatabaseBackend::Sqlite => {
                SimpleExpr::Custom("LOWER(HEX(player_report.id))".to_string())
            }
            _ => SimpleExpr::Custom(
                "REPLACE(LOWER(CAST(player_report.id AS TEXT)), '-', '')".to_string(),
            ),
        };
        let search = Condition::any()
            .add(Func::lower(Expr::col(PlayerReportColumn::ReporterName)).like(pattern.clone()))
            .add(Func::lower(Expr::col(PlayerReportColumn::ReportedName)).like(pattern))
            .add(id_expression.like(id_pattern));
        query = query.filter(search);
    }
    if let Some(from) = filter.from {
        query = query.filter(PlayerReportColumn::SubmittedAt.gte(from));
    }
    if let Some(to) = filter.to {
        query = query.filter(PlayerReportColumn::SubmittedAt.lt(to));
    }
    if filter.materials != ReportMaterialsFilter::All {
        query = query.filter(materials_filter_condition(filter.materials));
    }
    if let Some(status) = filter.archive_status.as_deref() {
        if status == ARCHIVE_READY {
            query = query.filter(confirmed_archive_filter());
        } else {
            query = query.filter(PlayerReportColumn::ArchiveStatus.eq(status));
        }
    }
    query
}

fn order_reports(
    query: sea_orm::Select<PlayerReport>,
    sort: ReportSort,
) -> sea_orm::Select<PlayerReport> {
    match sort {
        ReportSort::Desc => query
            .order_by_desc(PlayerReportColumn::SubmittedAt)
            .order_by_desc(PlayerReportColumn::Id),
        ReportSort::Asc => query
            .order_by_asc(PlayerReportColumn::SubmittedAt)
            .order_by_asc(PlayerReportColumn::Id),
    }
}

fn report_like_pattern(value: &str) -> LikeExpr {
    let escaped = value
        .to_lowercase()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    LikeExpr::new(format!("%{escaped}%")).escape('\\')
}

fn materials_filter_condition(filter: ReportMaterialsFilter) -> Condition {
    let reporter = material_ready_exists(ReportPlayerRole::Reporter);
    let reported = material_ready_exists(ReportPlayerRole::Reported);
    match filter {
        ReportMaterialsFilter::All => Condition::all(),
        ReportMaterialsFilter::Ready => Condition::all().add(reporter).add(reported),
        ReportMaterialsFilter::Partial => Condition::any()
            .add(
                Condition::all()
                    .add(reporter.clone())
                    .add(reported.clone().not()),
            )
            .add(Condition::all().add(reporter.not()).add(reported)),
        ReportMaterialsFilter::Unavailable => {
            Condition::all().add(reporter.not()).add(reported.not())
        }
    }
}

fn material_ready_exists(role: ReportPlayerRole) -> SimpleExpr {
    let participant_column = match role {
        ReportPlayerRole::Reporter => "reporter_uuid",
        ReportPlayerRole::Reported => "reported_uuid",
    };
    // All identifiers and constants are fixed above; no request value is interpolated.
    SimpleExpr::Custom(format!(
        "EXISTS (SELECT 1 FROM player_report_check AS filter_check INNER JOIN littlemice_check AS filter_lm ON filter_lm.id = filter_check.check_id WHERE filter_check.report_id = player_report.id AND filter_check.player_role = '{}' AND filter_check.player_uuid = player_report.{} AND filter_check.service_system_name = player_report.service_system_name AND filter_lm.player_uuid = filter_check.player_uuid AND filter_lm.service_system_name = player_report.service_system_name AND filter_lm.status = 'passed' AND filter_lm.screenshot_s3_key IS NOT NULL)",
        role.as_str(),
        participant_column
    ))
}

fn confirmed_archive_filter() -> Condition {
    Condition::all()
        .add(PlayerReportColumn::ArchiveStatus.eq(ARCHIVE_READY))
        .add(PlayerReportColumn::RecordingId.is_not_null())
        .add(PlayerReportColumn::ArchiveS3Key.is_not_null())
        .add(PlayerReportColumn::ArchiveSha256.is_not_null())
        .add(PlayerReportColumn::ArchiveSizeBytes.is_not_null())
        .add(PlayerReportColumn::ArchiveConfirmedAt.is_not_null())
}

#[derive(Clone, Copy)]
enum ReportNeighbor {
    Previous,
    Next,
}

pub async fn navigate_report(
    db: &DatabaseConnection,
    report_id: Uuid,
    filter: &ReportListFilter,
) -> Result<ReportNavigationResult, ReportError> {
    let current = PlayerReport::find_by_id(report_id)
        .one(db)
        .await?
        .ok_or_else(|| ReportError::NotFound("Report not found".to_string()))?;
    let included = filtered_reports_query(filter, db.get_database_backend())
        .filter(PlayerReportColumn::Id.eq(report_id))
        .one(db)
        .await?;
    if included.is_none() {
        return Ok(ReportNavigationResult::default());
    }

    let previous_id = report_neighbor(db, filter, &current, ReportNeighbor::Previous).await?;
    let next_id = report_neighbor(db, filter, &current, ReportNeighbor::Next).await?;
    Ok(ReportNavigationResult {
        previous_id,
        next_id,
    })
}

async fn report_neighbor(
    db: &DatabaseConnection,
    filter: &ReportListFilter,
    current: &PlayerReportModel,
    neighbor: ReportNeighbor,
) -> Result<Option<Uuid>, ReportError> {
    let newer = matches!(
        (filter.sort, neighbor),
        (ReportSort::Desc, ReportNeighbor::Previous) | (ReportSort::Asc, ReportNeighbor::Next)
    );
    let boundary = if newer {
        Condition::any()
            .add(PlayerReportColumn::SubmittedAt.gt(current.submitted_at))
            .add(
                Condition::all()
                    .add(PlayerReportColumn::SubmittedAt.eq(current.submitted_at))
                    .add(PlayerReportColumn::Id.gt(current.id)),
            )
    } else {
        Condition::any()
            .add(PlayerReportColumn::SubmittedAt.lt(current.submitted_at))
            .add(
                Condition::all()
                    .add(PlayerReportColumn::SubmittedAt.eq(current.submitted_at))
                    .add(PlayerReportColumn::Id.lt(current.id)),
            )
    };
    let ordering = match neighbor {
        ReportNeighbor::Previous => match filter.sort {
            ReportSort::Desc => ReportSort::Asc,
            ReportSort::Asc => ReportSort::Desc,
        },
        ReportNeighbor::Next => filter.sort,
    };
    let report = order_reports(
        filtered_reports_query(filter, db.get_database_backend()).filter(boundary),
        ordering,
    )
    .limit(1)
    .one(db)
    .await?;
    Ok(report.map(|report| report.id))
}

pub async fn update_delivery(
    db: &DatabaseConnection,
    service: &AuthenticatedServiceToken,
    report_id: Uuid,
    role: ReportPlayerRole,
    input: UpdateDeliveryInput,
) -> Result<PlayerReportCheckModel, ReportError> {
    let bundle = get_report_bundle(db, report_id).await?;
    ensure_service_access(&bundle.report, service)?;
    let check = bundle
        .checks
        .iter()
        .find(|item| item.player_role == role.as_str())
        .cloned()
        .ok_or_else(|| ReportError::NotFound("Report check not found".to_string()))?;
    if check.player_uuid != role.player_uuid(&bundle.report) {
        return Err(ReportError::Conflict(
            "Report check player does not match the report participant".to_string(),
        ));
    }

    if check.delivery_status != DELIVERY_NOT_REQUESTED {
        if delivery_matches(&check, &input) {
            return Ok(check);
        }
        return Err(ReportError::Conflict(
            "A different delivery result was already recorded for this report check".to_string(),
        ));
    }

    validate_delivery_input(&input)?;
    if let Some(check_id) = input.check_id {
        let littlemice = LittlemiceCheck::find_by_id(check_id)
            .one(db)
            .await?
            .ok_or_else(|| {
                ReportError::BadRequest("LittleMice check does not exist".to_string())
            })?;
        if littlemice.player_uuid != check.player_uuid {
            return Err(ReportError::Forbidden(
                "LittleMice check belongs to another player".to_string(),
            ));
        }
        if let Some(existing) = PlayerReportCheck::find()
            .filter(PlayerReportCheckColumn::CheckId.eq(check_id))
            .one(db)
            .await?
            && existing.id != check.id
        {
            return Err(ReportError::Conflict(
                "LittleMice check is already linked to another report participant".to_string(),
            ));
        }
    }

    let now = Utc::now();
    let mut active = <PlayerReportCheckActiveModel as Default>::default();
    active.check_id = Set(input.check_id);
    active.delivery_status = Set(input.status.clone());
    active.failure_reason = Set(input.failure_reason.clone());
    active.updated_at = Set(now);
    let updated = PlayerReportCheck::update_many()
        .set(active)
        .filter(PlayerReportCheckColumn::Id.eq(check.id))
        .filter(PlayerReportCheckColumn::DeliveryStatus.eq(DELIVERY_NOT_REQUESTED))
        .exec(db)
        .await;

    match updated {
        Ok(result) if result.rows_affected == 1 => {}
        Ok(_) => {
            let current = PlayerReportCheck::find_by_id(check.id)
                .one(db)
                .await?
                .ok_or_else(|| ReportError::NotFound("Report check not found".to_string()))?;
            if delivery_matches(&current, &input) {
                return Ok(current);
            }
            return Err(ReportError::Conflict(
                "A concurrent delivery result was already recorded".to_string(),
            ));
        }
        Err(error) if is_unique_violation(&error) => {
            return Err(ReportError::Conflict(
                "LittleMice check is already linked to another report participant".to_string(),
            ));
        }
        Err(error) => return Err(error.into()),
    }

    PlayerReportCheck::find_by_id(check.id)
        .one(db)
        .await?
        .ok_or_else(|| ReportError::NotFound("Report check not found".to_string()))
}

pub async fn update_record_tick(
    db: &DatabaseConnection,
    service: &AuthenticatedServiceToken,
    report_id: Uuid,
    record_tick: i64,
) -> Result<ReportBundle, ReportError> {
    if record_tick < 0 {
        return Err(ReportError::BadRequest(
            "recordTick must be non-negative".to_string(),
        ));
    }
    let bundle = get_report_bundle(db, report_id).await?;
    ensure_service_access(&bundle.report, service)?;
    if let Some(existing) = bundle.report.record_tick {
        if existing == record_tick {
            return Ok(bundle);
        }
        return Err(ReportError::Conflict(
            "A different record tick was already recorded".to_string(),
        ));
    }

    let now = Utc::now();
    let mut active = <PlayerReportActiveModel as Default>::default();
    active.record_tick = Set(Some(record_tick));
    active.updated_at = Set(now);
    let updated = PlayerReport::update_many()
        .set(active)
        .filter(PlayerReportColumn::Id.eq(report_id))
        .filter(PlayerReportColumn::RecordTick.is_null())
        .exec(db)
        .await?;
    if updated.rows_affected == 0 {
        let current = get_report_bundle(db, report_id).await?;
        if current.report.record_tick == Some(record_tick) {
            return Ok(current);
        }
        return Err(ReportError::Conflict(
            "A concurrent record tick was already recorded".to_string(),
        ));
    }
    get_report_bundle(db, report_id).await
}

pub async fn update_archive(
    db: &DatabaseConnection,
    owner_system_name: &str,
    report_id: Uuid,
    input: UpdateArchiveInput,
) -> Result<ReportBundle, ReportError> {
    validate_archive_input(&input)?;
    let bundle = get_report_bundle(db, report_id).await?;
    ensure_owner_access(&bundle.report, owner_system_name)?;
    if archive_binding_confirmed(&bundle.report) {
        return Err(ReportError::Conflict(
            "A confirmed READY archive cannot be changed by the status endpoint".to_string(),
        ));
    }
    let now = Utc::now();
    let mut active = <PlayerReportActiveModel as Default>::default();
    active.archive_status = Set(input.status);
    active.archive_error = Set(input.error);
    active.archive_updated_at = Set(now);
    active.updated_at = Set(now);
    let updated = PlayerReport::update_many()
        .set(active)
        .filter(PlayerReportColumn::Id.eq(report_id))
        .filter(PlayerReportColumn::ArchiveConfirmedAt.is_null())
        .exec(db)
        .await?;
    if updated.rows_affected == 0 {
        let current = get_report_bundle(db, report_id).await?;
        if archive_binding_confirmed(&current.report) {
            return Err(ReportError::Conflict(
                "A confirmed READY archive cannot be changed by the status endpoint".to_string(),
            ));
        }
        return Err(ReportError::Conflict(
            "Archive status changed concurrently; retry the status update".to_string(),
        ));
    }
    get_report_bundle(db, report_id).await
}

fn create_input_matches(model: &PlayerReportModel, input: &CreateReportInput) -> bool {
    let existing = CreateReportInput::from_model(model);
    if input.record_tick.is_some() && existing.record_tick != input.record_tick {
        return false;
    }
    CreateReportInput {
        record_tick: input.record_tick,
        ..existing
    } == *input
}

fn validate_create_input(input: &CreateReportInput) -> Result<(), ReportError> {
    if input.reporter.uuid == input.reported.uuid {
        return Err(ReportError::BadRequest(
            "Reporter and reported player must be different".to_string(),
        ));
    }
    if input.record_tick.is_some_and(|tick| tick < 0) {
        return Err(ReportError::BadRequest(
            "recordTick must be non-negative".to_string(),
        ));
    }
    Ok(())
}

fn validate_delivery_input(input: &UpdateDeliveryInput) -> Result<(), ReportError> {
    if !DELIVERY_STATUSES.contains(&input.status.as_str()) {
        return Err(ReportError::BadRequest(
            "Unsupported delivery status".to_string(),
        ));
    }
    if matches!(input.status.as_str(), "ACCEPTED" | "SEND_FAILED") && input.check_id.is_none() {
        return Err(ReportError::BadRequest(format!(
            "{} requires the checkId of this request",
            input.status
        )));
    }
    if STATUSES_WITHOUT_CHECK_ID.contains(&input.status.as_str()) && input.check_id.is_some() {
        return Err(ReportError::BadRequest(format!(
            "{} must not include a checkId",
            input.status
        )));
    }
    Ok(())
}

fn validate_archive_input(input: &UpdateArchiveInput) -> Result<(), ReportError> {
    if input.storage_key.is_some() {
        return Err(ReportError::BadRequest(
            "storageKey is assigned only by the backend after content upload".to_string(),
        ));
    }
    if ![ARCHIVE_PROCESSING, ARCHIVE_FAILED, ARCHIVE_UNAVAILABLE].contains(&input.status.as_str()) {
        return Err(ReportError::BadRequest(
            "Status endpoint accepts only PROCESSING, FAILED, or UNAVAILABLE with a null storageKey".to_string(),
        ));
    }
    Ok(())
}

fn delivery_matches(check: &PlayerReportCheckModel, input: &UpdateDeliveryInput) -> bool {
    check.delivery_status == input.status
        && check.check_id == input.check_id
        && check.failure_reason == input.failure_reason
}

fn ensure_owner_access(
    report: &PlayerReportModel,
    owner_system_name: &str,
) -> Result<(), ReportError> {
    if report.service_system_name != owner_system_name {
        return Err(ReportError::Forbidden(
            "Archive credential cannot access reports created by another service".to_string(),
        ));
    }
    Ok(())
}

fn ensure_service_access(
    report: &PlayerReportModel,
    service: &AuthenticatedServiceToken,
) -> Result<(), ReportError> {
    if report.service_system_name != service.system_name {
        return Err(ReportError::Forbidden(
            "Service token cannot access reports created by another service".to_string(),
        ));
    }
    Ok(())
}

fn is_unique_violation(error: &DbErr) -> bool {
    let message = error.to_string().to_lowercase();
    message.contains("unique")
        || message.contains("duplicate")
        || message.contains("constraint failed")
}
