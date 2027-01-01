use std::sync::Arc;

use aws_sdk_s3::Client as S3Client;
use sea_orm::DatabaseConnection;
use tokio::sync::RwLock;

use crate::app::config::AppConfig;
use crate::domains::auth::runtime::AuthRuntime;
use crate::services::discord_events::DiscordEventsRuntime;
use crate::services::email::EmailRuntime;
use crate::services::libertybans::{LibertyBansHistoryProvider, UnconfiguredLibertyBansProvider};
use crate::services::receipts::ReceiptRuntime;
use crate::services::site_accounts::{DirectUuidSiteAccountResolver, SiteAccountResolver};

pub struct AppState {
    pub config: AppConfig,
    pub db: DatabaseConnection,
    pub s3: S3Client,
    pub auth: AuthRuntime,
    pub discord_events: DiscordEventsRuntime,
    pub email: EmailRuntime,
    pub receipts: ReceiptRuntime,
    pub libertybans: Arc<dyn LibertyBansHistoryProvider>,
    pub site_accounts: Arc<dyn SiteAccountResolver>,
}

impl AppState {
    pub fn new(config: AppConfig, db: DatabaseConnection, s3: S3Client) -> Self {
        let email = EmailRuntime::new(&config.email);
        let receipts = ReceiptRuntime::new(&config.receipts);
        Self {
            config,
            db,
            s3,
            auth: AuthRuntime::new(),
            discord_events: DiscordEventsRuntime::new(),
            email,
            receipts,
            libertybans: Arc::new(UnconfiguredLibertyBansProvider),
            site_accounts: Arc::new(DirectUuidSiteAccountResolver),
        }
    }

    pub fn with_libertybans_provider(
        mut self,
        provider: Arc<dyn LibertyBansHistoryProvider>,
    ) -> Self {
        self.libertybans = provider;
        self
    }

    pub fn with_site_account_resolver(mut self, resolver: Arc<dyn SiteAccountResolver>) -> Self {
        self.site_accounts = resolver;
        self
    }
}

pub type SharedAppState = Arc<RwLock<AppState>>;
pub type AppStateExtractor = axum::extract::State<SharedAppState>;
