use crate::app::config::DatabaseConfig;
use crate::services::metrics_migration::CreateMetricsTables;
use crate::services::migration::{
    AddAssetDefinitionGunskinColumns, AddAuthRayRegistrationColumns,
    AddLittlemiceCheckScreenshot2Columns, AddLootboxRewardCompensationColumns,
    AddPlayerReportArchiveBindingColumns, AddShopOrderPaymentLifecycleColumns,
    AddShopPaymentAttemptProviderIndex, AddUserDeactivationReasonColumn, AddUserSquadIdColumn,
    AddUserSuperuserColumn, CreateAppKvTable, CreateAssetDefinitionTable, CreateAuditLogTable,
    CreateAuthRayTable, CreateDefaultSkinTable, CreateDiscordBroadcastTable,
    CreateDiscordDeliveryTable, CreateEmailDeliveryTable, CreateInventoryOperationTable,
    CreateLittlemiceCheckTable, CreateLootboxDefinitionTable, CreateLootboxDropDefinitionTable,
    CreateLootboxOpenOperationTable, CreatePlayerReportTables, CreateReferralTables,
    CreateReportArchiveUploaderTable, CreateServiceTokenAuditTable, CreateServiceTokenTable,
    CreateShopOrderTable, CreateShopPaymentAttemptTable, CreateShopProductLocaleTable,
    CreateShopProductTable, CreateShopReceiptTable, CreateSquadInviteTable, CreateSquadTable,
    CreateUserEntitlementTable, CreateUserExpirableAssetTable, CreateUserRestrictionTable,
    CreateUserSelectedGunskinTable, CreateUserStackableAssetTable, CreateUserTable,
    CreateWalletBalanceTable, CreateWalletTransactionTable,
};
use anyhow::Result;
use sea_orm::{Database, DatabaseConnection};
use sea_orm_migration::prelude::*;
use sea_orm_migration::{MigrationTrait, SchemaManager};

pub async fn connect_db(config: &DatabaseConfig) -> Result<DatabaseConnection> {
    let db = Database::connect(config.db_url.as_str()).await?;
    Ok(db)
}

pub async fn run_migrations(db: &DatabaseConnection) -> Result<()> {
    let schema_manager = SchemaManager::new(db);
    CreateAppKvTable.up(&schema_manager).await?;
    CreateAuthRayTable.up(&schema_manager).await?;
    AddAuthRayRegistrationColumns.up(&schema_manager).await?;
    CreateUserTable.up(&schema_manager).await?;
    AddUserSuperuserColumn.up(&schema_manager).await?;
    AddUserDeactivationReasonColumn.up(&schema_manager).await?;
    AddUserSquadIdColumn.up(&schema_manager).await?;
    CreateAuditLogTable.up(&schema_manager).await?;
    CreateSquadTable.up(&schema_manager).await?;
    CreateSquadInviteTable.up(&schema_manager).await?;
    CreateUserRestrictionTable.up(&schema_manager).await?;
    CreateAssetDefinitionTable.up(&schema_manager).await?;
    CreateUserStackableAssetTable.up(&schema_manager).await?;
    CreateUserEntitlementTable.up(&schema_manager).await?;
    CreateUserExpirableAssetTable.up(&schema_manager).await?;
    CreateInventoryOperationTable.up(&schema_manager).await?;
    CreateLittlemiceCheckTable.up(&schema_manager).await?;
    AddLittlemiceCheckScreenshot2Columns
        .up(&schema_manager)
        .await?;
    CreateWalletBalanceTable.up(&schema_manager).await?;
    CreateWalletTransactionTable.up(&schema_manager).await?;
    CreateDefaultSkinTable.up(&schema_manager).await?;
    CreateServiceTokenTable.up(&schema_manager).await?;
    CreateServiceTokenAuditTable.up(&schema_manager).await?;
    CreateLootboxDefinitionTable.up(&schema_manager).await?;
    CreateLootboxDropDefinitionTable.up(&schema_manager).await?;
    CreateLootboxOpenOperationTable.up(&schema_manager).await?;
    AddLootboxRewardCompensationColumns
        .up(&schema_manager)
        .await?;
    CreateShopProductTable.up(&schema_manager).await?;
    CreateShopProductLocaleTable.up(&schema_manager).await?;
    CreateShopOrderTable.up(&schema_manager).await?;
    CreateShopPaymentAttemptTable.up(&schema_manager).await?;
    CreateShopReceiptTable.up(&schema_manager).await?;
    CreateDiscordBroadcastTable.up(&schema_manager).await?;
    CreateDiscordDeliveryTable.up(&schema_manager).await?;
    CreateEmailDeliveryTable.up(&schema_manager).await?;
    AddShopOrderPaymentLifecycleColumns
        .up(&schema_manager)
        .await?;
    AddShopPaymentAttemptProviderIndex
        .up(&schema_manager)
        .await?;
    AddAssetDefinitionGunskinColumns.up(&schema_manager).await?;
    CreateUserSelectedGunskinTable.up(&schema_manager).await?;
    CreateReferralTables.up(&schema_manager).await?;
    CreateMetricsTables.up(&schema_manager).await?;
    CreatePlayerReportTables.up(&schema_manager).await?;
    use crate::entities::report_punishment::{Column, Entity};
    schema_manager
        .create_table(
            sea_orm::Schema::new(db.get_database_backend())
                .create_table_from_entity(Entity)
                .if_not_exists()
                .to_owned(),
        )
        .await?;
    for (name, columns) in [
        (
            "idx_punishment_queue",
            vec![Column::ServiceSystemName, Column::Status, Column::CreatedAt],
        ),
        ("idx_punishment_report", vec![Column::ReportId]),
        (
            "idx_punishment_player",
            vec![Column::PlayerUuid, Column::CreatedAt],
        ),
    ] {
        let mut index = Index::create();
        index.name(name).table(Entity).if_not_exists();
        for column in columns {
            index.col(column);
        }
        schema_manager.create_index(index.to_owned()).await?;
    }
    AddPlayerReportArchiveBindingColumns
        .up(&schema_manager)
        .await?;
    CreateReportArchiveUploaderTable.up(&schema_manager).await?;
    Ok(())
}
