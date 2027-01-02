use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "report_punishment")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub report_id: Option<Uuid>,
    pub actor_id: Uuid,
    pub player_uuid: Uuid,
    pub service_system_name: String,
    pub action: String,
    pub duration: String,
    #[sea_orm(column_type = "Text")]
    pub reason: String,
    pub status: String,
    pub punishment_id: Option<String>,
    pub created_at: DateTimeUtc,
    pub claimed_at: Option<DateTimeUtc>,
    pub completed_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    pub fn current_status(&self) -> &str {
        let now = chrono::Utc::now();
        match self.status.as_str() {
            "PENDING" if self.created_at <= now - chrono::Duration::seconds(20) => "EXPIRED",
            "CLAIMED"
                if self
                    .claimed_at
                    .is_some_and(|at| at <= now - chrono::Duration::seconds(60)) =>
            {
                "UNKNOWN"
            }
            status => status,
        }
    }
}
