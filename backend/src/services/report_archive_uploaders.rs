use anyhow::{Result, anyhow, bail};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Set};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::app::config::AppConfig;
use crate::entities::{
    ReportArchiveUploader, ReportArchiveUploaderActiveModel, ReportArchiveUploaderColumn,
    ReportArchiveUploaderModel, ServiceToken, ServiceTokenColumn,
};
use crate::services::service_tokens::validate_system_name;

const TOKEN_PREFIX_LEN: usize = 12;

#[derive(Clone, Debug)]
pub struct CreateArchiveUploaderInput {
    pub owner_system_name: String,
    pub description: Option<String>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub actor_user_id: Uuid,
}

#[derive(Clone, Debug)]
pub struct RotateArchiveUploaderInput {
    pub uploader_id: Uuid,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub actor_user_id: Uuid,
    pub reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct RevokeArchiveUploaderInput {
    pub uploader_id: Uuid,
    pub actor_user_id: Uuid,
    pub reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArchiveUploaderSecret {
    pub model: ReportArchiveUploaderModel,
    pub plaintext_token: String,
}

#[derive(Clone, Debug)]
pub struct AuthenticatedArchiveUploader {
    pub id: Uuid,
    pub owner_system_name: String,
}

pub async fn list_uploaders(
    db: &sea_orm::DatabaseConnection,
) -> Result<Vec<ReportArchiveUploaderModel>> {
    ReportArchiveUploader::find()
        .order_by_asc(ReportArchiveUploaderColumn::OwnerSystemName)
        .order_by_asc(ReportArchiveUploaderColumn::CreatedAt)
        .all(db)
        .await
        .map_err(Into::into)
}

pub async fn get_uploader(
    db: &sea_orm::DatabaseConnection,
    uploader_id: Uuid,
) -> Result<ReportArchiveUploaderModel> {
    ReportArchiveUploader::find_by_id(uploader_id)
        .one(db)
        .await?
        .ok_or_else(|| anyhow!("Archive uploader not found"))
}

pub async fn create_uploader(
    db: &sea_orm::DatabaseConnection,
    config: &AppConfig,
    input: CreateArchiveUploaderInput,
) -> Result<ArchiveUploaderSecret> {
    let owner_system_name = validate_system_name(&input.owner_system_name)?;
    ensure_owner_exists(db, &owner_system_name).await?;
    let plaintext_token = generate_plaintext_token();
    let (token_prefix, secret) = parse_plaintext_token(&plaintext_token)?;
    let now = chrono::Utc::now();
    let model = ReportArchiveUploaderActiveModel {
        id: Set(Uuid::new_v4()),
        owner_system_name: Set(owner_system_name),
        token_prefix: Set(token_prefix.to_string()),
        token_hash: Set(hash_secret(secret, config)),
        is_active: Set(true),
        expires_at: Set(input.expires_at),
        last_used_at: Set(None),
        description: Set(normalize_optional_string(input.description)),
        created_by_user_id: Set(input.actor_user_id),
        rotated_from_id: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(db)
    .await?;
    Ok(ArchiveUploaderSecret {
        model,
        plaintext_token,
    })
}

pub async fn rotate_uploader(
    db: &sea_orm::DatabaseConnection,
    config: &AppConfig,
    input: RotateArchiveUploaderInput,
) -> Result<ArchiveUploaderSecret> {
    let existing = get_uploader(db, input.uploader_id).await?;
    if !existing.is_active {
        bail!("Archive uploader is already inactive");
    }
    let now = chrono::Utc::now();
    let mut old_active: ReportArchiveUploaderActiveModel = existing.clone().into();
    old_active.is_active = Set(false);
    old_active.updated_at = Set(now);
    old_active.update(db).await?;

    let plaintext_token = generate_plaintext_token();
    let (token_prefix, secret) = parse_plaintext_token(&plaintext_token)?;
    let model = ReportArchiveUploaderActiveModel {
        id: Set(Uuid::new_v4()),
        owner_system_name: Set(existing.owner_system_name.clone()),
        token_prefix: Set(token_prefix.to_string()),
        token_hash: Set(hash_secret(secret, config)),
        is_active: Set(true),
        expires_at: Set(input.expires_at.or(existing.expires_at)),
        last_used_at: Set(None),
        description: Set(existing.description.clone()),
        created_by_user_id: Set(input.actor_user_id),
        rotated_from_id: Set(Some(existing.id)),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(db)
    .await?;
    Ok(ArchiveUploaderSecret {
        model,
        plaintext_token,
    })
}

pub async fn revoke_uploader(
    db: &sea_orm::DatabaseConnection,
    input: RevokeArchiveUploaderInput,
) -> Result<ReportArchiveUploaderModel> {
    let existing = get_uploader(db, input.uploader_id).await?;
    if !existing.is_active {
        return Ok(existing);
    }
    let mut active: ReportArchiveUploaderActiveModel = existing.into();
    active.is_active = Set(false);
    active.updated_at = Set(chrono::Utc::now());
    let updated = active.update(db).await?;
    Ok(updated)
}

pub async fn authenticate_uploader(
    db: &sea_orm::DatabaseConnection,
    config: &AppConfig,
    token: &str,
) -> Result<AuthenticatedArchiveUploader> {
    let (token_prefix, secret) = parse_plaintext_token(token)?;
    let model = ReportArchiveUploader::find()
        .filter(ReportArchiveUploaderColumn::TokenPrefix.eq(token_prefix))
        .one(db)
        .await?
        .ok_or_else(|| anyhow!("Archive uploader not found"))?;
    if !model.is_active {
        bail!("Archive uploader is inactive");
    }
    if model
        .expires_at
        .is_some_and(|expires| expires <= chrono::Utc::now())
    {
        bail!("Archive uploader expired");
    }
    if hash_secret(secret, config) != model.token_hash {
        bail!("Archive uploader token invalid");
    }

    let mut active: ReportArchiveUploaderActiveModel = model.clone().into();
    active.last_used_at = Set(Some(chrono::Utc::now()));
    active.updated_at = Set(chrono::Utc::now());
    let _ = active.update(db).await;
    Ok(AuthenticatedArchiveUploader {
        id: model.id,
        owner_system_name: model.owner_system_name,
    })
}

async fn ensure_owner_exists(
    db: &sea_orm::DatabaseConnection,
    owner_system_name: &str,
) -> Result<()> {
    let owner = ServiceToken::find()
        .filter(ServiceTokenColumn::SystemName.eq(owner_system_name))
        .one(db)
        .await?;
    if owner.is_none() {
        bail!("Owner service system does not exist");
    }
    Ok(())
}

fn hash_secret(secret: &str, config: &AppConfig) -> String {
    let mut hasher = Sha256::new();
    hasher.update(config.jwt_secret.as_bytes());
    hasher.update(b":report_archive_uploader:");
    hasher.update(secret.as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn generate_plaintext_token() -> String {
    let prefix = Uuid::new_v4().simple().to_string()[..TOKEN_PREFIX_LEN].to_string();
    let secret = format!(
        "{}{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    format!("svca_{prefix}_{secret}")
}

fn parse_plaintext_token(token: &str) -> Result<(&str, &str)> {
    let mut parts = token.split('_');
    let kind = parts
        .next()
        .ok_or_else(|| anyhow!("Invalid archive uploader token"))?;
    let prefix = parts
        .next()
        .ok_or_else(|| anyhow!("Invalid archive uploader token"))?;
    let secret = parts
        .next()
        .ok_or_else(|| anyhow!("Invalid archive uploader token"))?;
    if kind != "svca"
        || prefix.len() != TOKEN_PREFIX_LEN
        || secret.trim().is_empty()
        || parts.next().is_some()
    {
        bail!("Invalid archive uploader token");
    }
    Ok((prefix, secret))
}

fn normalize_optional_string(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}
