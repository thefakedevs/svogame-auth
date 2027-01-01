use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "player_report_check")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub report_id: Uuid,
    pub player_role: String,
    pub player_uuid: Uuid,
    pub check_id: Option<Uuid>,
    pub delivery_status: String,
    #[sea_orm(column_type = "Text")]
    pub failure_reason: Option<String>,
    pub service_token_id: Uuid,
    pub service_system_name: String,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
