use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sea_orm::{
    ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, FromQueryResult,
    Statement,
};
use tokio::sync::OnceCell;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibertyBansPunishment {
    pub id: String,
    pub punishment_type: String,
    pub state: String,
    pub reason: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LibertyBansError {
    #[error("LibertyBans provider is not configured")]
    Unconfigured,
    #[error("LibertyBans history source is unavailable")]
    Unavailable,
}

#[async_trait]
pub trait LibertyBansHistoryProvider: Send + Sync {
    async fn history(
        &self,
        player_uuid: Uuid,
    ) -> Result<Vec<LibertyBansPunishment>, LibertyBansError>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnconfiguredLibertyBansProvider;

#[async_trait]
impl LibertyBansHistoryProvider for UnconfiguredLibertyBansProvider {
    async fn history(
        &self,
        _player_uuid: Uuid,
    ) -> Result<Vec<LibertyBansPunishment>, LibertyBansError> {
        Err(LibertyBansError::Unconfigured)
    }
}

pub fn from_env() -> Arc<dyn LibertyBansHistoryProvider> {
    match std::env::var("LIBERTYBANS_DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => from_url(url),
        _ => Arc::new(UnconfiguredLibertyBansProvider),
    }
}

pub fn from_url(url: String) -> Arc<dyn LibertyBansHistoryProvider> {
    Arc::new(PostgresHistory {
        url,
        pool: OnceCell::new(),
    })
}

// Keep the site's database and its migrations entirely separate from LibertyBans.
// Retry a failed initial connection on the next request without blocking site startup.
struct PostgresHistory {
    url: String,
    pool: OnceCell<DatabaseConnection>,
}

#[derive(FromQueryResult)]
struct HistoryRow {
    id: i64,
    kind: i16,
    reason: Option<String>,
    started: i64,
    ends: i64,
    active: bool,
}

impl HistoryRow {
    fn punishment(self, now: i64) -> Result<LibertyBansPunishment, LibertyBansError> {
        let punishment_type = match self.kind {
            0 => "BAN",
            1 => "MUTE",
            2 => "WARN",
            3 => "KICK",
            _ => return Err(LibertyBansError::Unavailable),
        };
        let state = if self.kind == 3 {
            "completed"
        } else if self.ends != 0 && self.ends <= now {
            "expired"
        } else if self.active {
            "active"
        } else {
            "revoked"
        };
        let timestamp =
            |seconds| DateTime::from_timestamp(seconds, 0).ok_or(LibertyBansError::Unavailable);
        Ok(LibertyBansPunishment {
            id: self.id.to_string(),
            punishment_type: punishment_type.to_owned(),
            state: state.to_owned(),
            reason: self.reason,
            created_at: Some(timestamp(self.started)?),
            expires_at: (self.ends != 0).then(|| timestamp(self.ends)).transpose()?,
            // Version 1.2.0-M1 does not record a revocation timestamp in simple_history.
            revoked_at: None,
        })
    }
}

#[async_trait]
impl LibertyBansHistoryProvider for PostgresHistory {
    async fn history(
        &self,
        player_uuid: Uuid,
    ) -> Result<Vec<LibertyBansPunishment>, LibertyBansError> {
        let db = self
            .pool
            .get_or_try_init(|| async {
                if !(self.url.starts_with("postgres://") || self.url.starts_with("postgresql://")) {
                    return Err(LibertyBansError::Unavailable);
                }
                let mut opts = ConnectOptions::new(self.url.clone());
                opts.min_connections(0)
                    .max_connections(4)
                    .connect_timeout(Duration::from_secs(2))
                    .acquire_timeout(Duration::from_secs(2))
                    .idle_timeout(Duration::from_secs(60))
                    .sqlx_logging(false);
                Database::connect(opts)
                    .await
                    .map_err(|_| LibertyBansError::Unavailable)
            })
            .await?;
        let rows = db
            .query_all(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT id, kind, reason, started, ends, active FROM reporting.player_history \
             WHERE player_uuid = $1 ORDER BY started DESC, id DESC LIMIT 100",
                [player_uuid.into()],
            ))
            .await
            .map_err(|_| LibertyBansError::Unavailable)?;
        let now = Utc::now().timestamp();
        rows.iter()
            .map(|row| {
                HistoryRow::from_query_result(row, "")
                    .map_err(|_| LibertyBansError::Unavailable)?
                    .punishment(now)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: i16, active: bool, ends: i64) -> HistoryRow {
        HistoryRow {
            id: 8,
            kind,
            active,
            started: 100,
            ends,
            reason: None,
        }
    }

    #[test]
    fn distinguishes_permanent_expired_removed_and_instant_actions() {
        let permanent = row(0, true, 0).punishment(200).unwrap();
        assert_eq!(permanent.punishment_type, "BAN");
        assert_eq!(permanent.state, "active");
        assert!(permanent.expires_at.is_none());
        assert_eq!(permanent.created_at.unwrap().timestamp(), 100);
        assert_eq!(row(1, true, 200).punishment(200).unwrap().state, "expired");
        assert_eq!(row(1, false, 199).punishment(200).unwrap().state, "expired");
        let removed = row(2, false, 201).punishment(200).unwrap();
        assert_eq!(removed.state, "revoked");
        assert!(removed.revoked_at.is_none());
        assert_eq!(row(3, false, 0).punishment(200).unwrap().state, "completed");
        assert!(row(4, false, 0).punishment(200).is_err());
        assert!(row(0, true, i64::MAX).punishment(200).is_err());
    }
}
