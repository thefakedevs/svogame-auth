use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "player_report")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub match_id: Uuid,
    pub reporter_uuid: Uuid,
    pub reporter_name: String,
    pub reporter_team: String,
    pub reported_uuid: Uuid,
    pub reported_name: String,
    pub reported_team: String,
    pub map_name: String,
    pub mode_name: String,
    #[sea_orm(column_type = "Text")]
    pub reason: String,
    pub submitted_at: DateTimeUtc,
    pub record_tick: Option<i64>,
    pub service_token_id: Uuid,
    pub service_system_name: String,
    pub recording_id: Option<Uuid>,
    pub review_status: String,
    pub archive_status: String,
    #[sea_orm(column_type = "Text")]
    pub archive_error: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub archive_s3_key: Option<String>,
    pub archive_sha256: Option<String>,
    pub archive_size_bytes: Option<i64>,
    pub archive_confirmed_at: Option<DateTimeUtc>,
    pub archive_updated_at: DateTimeUtc,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
