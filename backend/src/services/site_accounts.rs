use std::collections::HashMap;

use async_trait::async_trait;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use uuid::Uuid;

use crate::entities::{User, UserColumn};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteAccount {
    pub id: Uuid,
    pub avatar_url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SiteAccountError {
    #[error("Site account resolver is not configured")]
    Unconfigured,
    #[error("Site account resolver is unavailable")]
    Unavailable,
}

#[async_trait]
pub trait SiteAccountResolver: Send + Sync {
    async fn resolve_many(
        &self,
        db: &DatabaseConnection,
        player_uuids: &[Uuid],
    ) -> Result<HashMap<Uuid, SiteAccount>, SiteAccountError>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DirectUuidSiteAccountResolver;

#[async_trait]
impl SiteAccountResolver for DirectUuidSiteAccountResolver {
    async fn resolve_many(
        &self,
        db: &DatabaseConnection,
        player_uuids: &[Uuid],
    ) -> Result<HashMap<Uuid, SiteAccount>, SiteAccountError> {
        if player_uuids.is_empty() {
            return Ok(HashMap::new());
        }
        let users = User::find()
            .filter(UserColumn::Id.is_in(player_uuids.iter().copied()))
            .all(db)
            .await
            .map_err(|_| SiteAccountError::Unavailable)?;
        Ok(users
            .into_iter()
            .map(|user| {
                (
                    user.id,
                    SiteAccount {
                        id: user.id,
                        avatar_url: user.avatar_url,
                    },
                )
            })
            .collect())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnconfiguredSiteAccountResolver;

#[async_trait]
impl SiteAccountResolver for UnconfiguredSiteAccountResolver {
    async fn resolve_many(
        &self,
        _db: &DatabaseConnection,
        _player_uuids: &[Uuid],
    ) -> Result<HashMap<Uuid, SiteAccount>, SiteAccountError> {
        Err(SiteAccountError::Unconfigured)
    }
}
