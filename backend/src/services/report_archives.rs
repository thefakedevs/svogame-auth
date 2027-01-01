use std::collections::HashSet;
use std::io::{Cursor, Read, Seek, SeekFrom};

use aws_sdk_s3::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::types::{CompletedMultipartUpload, CompletedPart};
use axum::body::Body;
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use futures_util::StreamExt;
use sea_orm::{
    ActiveValue::Set, ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter,
};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

use crate::app::config::AppConfig;
use crate::entities::{
    PlayerReport, PlayerReportActiveModel, PlayerReportColumn, PlayerReportModel,
};
use crate::services::reports::{
    self, ARCHIVE_READY, ReportBundle, ReportError, archive_binding_confirmed,
};

pub const ARCHIVE_MAX_BYTES: u64 = 256 * 1024 * 1024;
pub const ARCHIVE_MAX_BODY_BYTES: usize = ARCHIVE_MAX_BYTES as usize;
pub const ARCHIVE_UPLOAD_TIMEOUT_SECS: u64 = 120;
const MAX_ZIP_ENTRIES: usize = 4096;
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct ArchiveUploadMetadata {
    pub report_id: Uuid,
    pub match_id: Uuid,
    pub recording_id: Uuid,
    pub record_tick: i64,
    pub sha256: String,
    pub content_length: u64,
}

struct ValidatedArchive {
    _file: NamedTempFile,
    size_bytes: u64,
    sha256: String,
}

pub async fn upload_archive(
    db: &DatabaseConnection,
    s3: &aws_sdk_s3::Client,
    config: &AppConfig,
    owner_system_name: &str,
    metadata: ArchiveUploadMetadata,
    body: Body,
) -> Result<ReportBundle, ReportError> {
    validate_metadata(&metadata)?;
    precheck_upload(db, owner_system_name, &metadata).await?;
    let validated = read_and_validate(body, &metadata).await?;
    let current = precheck_upload(db, owner_system_name, &metadata).await?;
    let key = archive_key(&metadata);
    if archive_binding_confirmed(&current.report) {
        if current.report.archive_s3_key.as_deref() != Some(key.as_str()) {
            return Err(ReportError::Conflict(
                "Confirmed archive key does not match the expected binding".to_string(),
            ));
        }
        match verify_archive_object(s3, &config.s3.bucket, &key, &validated).await? {
            ArchiveObjectState::Present => return Ok(current),
            ArchiveObjectState::Missing => {}
            ArchiveObjectState::Mismatch => {
                return Err(ReportError::Conflict(
                    "Confirmed archive object does not match its binding".to_string(),
                ));
            }
        }
    }

    let uploaded_here = put_archive_object(s3, &config.s3.bucket, &key, &validated).await?;

    match verify_archive_object(s3, &config.s3.bucket, &key, &validated).await {
        Ok(ArchiveObjectState::Present) => {}
        Ok(ArchiveObjectState::Missing) => {
            return Err(reject_unverified_upload(
                db,
                s3,
                &config.s3.bucket,
                &metadata,
                &key,
                uploaded_here,
                storage_error(),
            )
            .await);
        }
        Ok(ArchiveObjectState::Mismatch) => {
            return Err(reject_unverified_upload(
                db,
                s3,
                &config.s3.bucket,
                &metadata,
                &key,
                uploaded_here,
                ReportError::Conflict(
                    "Archive object content does not match the upload".to_string(),
                ),
            )
            .await);
        }
        Err(error) => {
            return Err(reject_unverified_upload(
                db,
                s3,
                &config.s3.bucket,
                &metadata,
                &key,
                uploaded_here,
                error,
            )
            .await);
        }
    }

    finalize_binding(
        db,
        s3,
        &config.s3.bucket,
        &metadata,
        &validated,
        &key,
        uploaded_here,
    )
    .await
}

const MULTIPART_PART_BYTES: usize = 8 * 1024 * 1024;
const MAX_PART_ATTEMPTS: usize = 3;

async fn put_archive_object(
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    key: &str,
    validated: &ValidatedArchive,
) -> Result<bool, ReportError> {
    if validated.size_bytes as usize <= MULTIPART_PART_BYTES {
        let bytes = tokio::fs::read(validated._file.path())
            .await
            .map_err(|_| storage_error())?;
        if bytes.len() as u64 != validated.size_bytes || bytes.len() > MULTIPART_PART_BYTES {
            return Err(storage_error());
        }
        return match s3
            .put_object()
            .bucket(bucket)
            .key(key)
            .content_type("application/zip")
            .content_length(validated.size_bytes as i64)
            .if_none_match("*")
            .body(ByteStream::from(bytes))
            .send()
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if is_precondition_failed(&error) => Ok(false),
            Err(_) => Err(storage_error()),
        };
    }

    let created = s3
        .create_multipart_upload()
        .bucket(bucket)
        .key(key)
        .content_type("application/zip")
        .send()
        .await
        .map_err(|_| storage_error())?;
    let upload_id = created.upload_id().ok_or_else(storage_error)?.to_string();
    let uploaded = upload_multipart_parts(s3, bucket, key, &upload_id, validated).await;
    if !matches!(&uploaded, Ok(true)) {
        let _ = s3
            .abort_multipart_upload()
            .bucket(bucket)
            .key(key)
            .upload_id(&upload_id)
            .send()
            .await;
    }
    uploaded
}

async fn upload_multipart_parts(
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    key: &str,
    upload_id: &str,
    validated: &ValidatedArchive,
) -> Result<bool, ReportError> {
    let mut file = tokio::fs::File::open(validated._file.path())
        .await
        .map_err(|_| storage_error())?;
    let mut parts = Vec::new();
    let mut part_number = 1_i32;
    loop {
        let mut bytes = Vec::with_capacity(MULTIPART_PART_BYTES);
        let read = (&mut file)
            .take(MULTIPART_PART_BYTES as u64)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| storage_error())?;
        if read == 0 {
            break;
        }
        if bytes.len() > MULTIPART_PART_BYTES {
            return Err(storage_error());
        }
        parts.push(upload_part_with_retry(s3, bucket, key, upload_id, part_number, bytes).await?);
        part_number = part_number.checked_add(1).ok_or_else(storage_error)?;
    }
    if parts.is_empty() {
        return Err(storage_error());
    }

    let completed = CompletedMultipartUpload::builder()
        .set_parts(Some(parts))
        .build();
    match s3
        .complete_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(upload_id)
        .multipart_upload(completed)
        .if_none_match("*")
        .send()
        .await
    {
        Ok(_) => Ok(true),
        Err(error) if is_precondition_failed(&error) => Ok(false),
        Err(_) => Err(storage_error()),
    }
}

async fn upload_part_with_retry(
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    key: &str,
    upload_id: &str,
    part_number: i32,
    bytes: Vec<u8>,
) -> Result<CompletedPart, ReportError> {
    let checksum = BASE64_STANDARD.encode(Sha256::digest(&bytes));
    for attempt in 0..MAX_PART_ATTEMPTS {
        let result = s3
            .upload_part()
            .bucket(bucket)
            .key(key)
            .upload_id(upload_id)
            .part_number(part_number)
            .content_length(bytes.len() as i64)
            .checksum_sha256(checksum.clone())
            .body(ByteStream::from(bytes.clone()))
            .send()
            .await;
        match result {
            Ok(output) => {
                return Ok(CompletedPart::builder()
                    .part_number(part_number)
                    .set_e_tag(output.e_tag().map(str::to_string))
                    .set_checksum_sha256(Some(checksum))
                    .build());
            }
            Err(error) => {
                if !is_temporary_storage_error(&error) || attempt + 1 == MAX_PART_ATTEMPTS {
                    return Err(storage_error());
                }
            }
        }
    }
    Err(storage_error())
}

fn is_temporary_storage_error<E: ProvideErrorMetadata>(error: &SdkError<E>) -> bool {
    match error {
        SdkError::DispatchFailure(_) | SdkError::TimeoutError(_) => true,
        _ => raw_http_status(error)
            .is_some_and(|status| matches!(status, 408 | 429 | 500 | 502 | 503 | 504)),
    }
}

pub async fn confirmed_archive(
    db: &DatabaseConnection,
    report_id: Uuid,
) -> Result<PlayerReportModel, ReportError> {
    let bundle = reports::get_report_bundle(db, report_id).await?;
    if !archive_binding_confirmed(&bundle.report) {
        return Err(ReportError::Conflict(
            "Archive is not confirmed and ready".to_string(),
        ));
    }
    Ok(bundle.report)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ArchiveObjectState {
    Present,
    Missing,
    Mismatch,
}

fn raw_http_status<E>(error: &SdkError<E>) -> Option<u16> {
    error
        .raw_response()
        .map(|response| response.status().as_u16())
}

fn is_precondition_failed<E: ProvideErrorMetadata>(error: &SdkError<E>) -> bool {
    raw_http_status(error) == Some(412)
        || error
            .as_service_error()
            .and_then(|service_error| service_error.code())
            .is_some_and(|code| {
                let code = code.to_lowercase();
                code.contains("precondition") || code.contains("412")
            })
}

pub fn is_missing_object_error<E: ProvideErrorMetadata>(error: &SdkError<E>) -> bool {
    raw_http_status(error) == Some(404)
        || error
            .as_service_error()
            .and_then(|service_error| service_error.code())
            .is_some_and(|code| matches!(code, "NoSuchKey" | "NotFound" | "404" | "NoSuchBucket"))
}

async fn verify_archive_object(
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    key: &str,
    validated: &ValidatedArchive,
) -> Result<ArchiveObjectState, ReportError> {
    let object = match s3.get_object().bucket(bucket).key(key).send().await {
        Ok(object) => object,
        Err(error) => {
            if is_missing_object_error(&error) {
                return Ok(ArchiveObjectState::Missing);
            }
            return Err(storage_error());
        }
    };
    if object
        .content_length()
        .is_some_and(|size| size != validated.size_bytes as i64)
    {
        return Ok(ArchiveObjectState::Mismatch);
    }

    let mut body = object.body.into_async_read();
    let mut hasher = Sha256::new();
    let mut total_bytes = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = body.read(&mut buffer).await.map_err(|_| storage_error())?;
        if read == 0 {
            break;
        }
        total_bytes = total_bytes.saturating_add(read as u64);
        if total_bytes > validated.size_bytes {
            return Ok(ArchiveObjectState::Mismatch);
        }
        hasher.update(&buffer[..read]);
    }
    if total_bytes != validated.size_bytes || format!("{:x}", hasher.finalize()) != validated.sha256
    {
        return Ok(ArchiveObjectState::Mismatch);
    }
    Ok(ArchiveObjectState::Present)
}

async fn reject_unverified_upload(
    db: &DatabaseConnection,
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    metadata: &ArchiveUploadMetadata,
    key: &str,
    uploaded_here: bool,
    error: ReportError,
) -> ReportError {
    if let Ok(current) = reports::get_report_bundle(db, metadata.report_id).await {
        cleanup_loser(s3, bucket, key, uploaded_here, &current.report).await;
    }
    error
}

fn validate_metadata(metadata: &ArchiveUploadMetadata) -> Result<(), ReportError> {
    if metadata.record_tick < 0 {
        return Err(ReportError::BadRequest(
            "X-Record-Tick must be non-negative".to_string(),
        ));
    }
    if metadata.content_length == 0 {
        return Err(ReportError::BadRequest("ZIP body is empty".to_string()));
    }
    if metadata.content_length > ARCHIVE_MAX_BYTES {
        return Err(ReportError::PayloadTooLarge(
            "ZIP exceeds the 256 MiB limit".to_string(),
        ));
    }
    if metadata.sha256.len() != 64
        || !metadata
            .sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(ReportError::BadRequest(
            "X-Archive-Sha256 must contain 64 lowercase hex characters".to_string(),
        ));
    }
    Ok(())
}

async fn precheck_upload(
    db: &DatabaseConnection,
    owner_system_name: &str,
    metadata: &ArchiveUploadMetadata,
) -> Result<ReportBundle, ReportError> {
    let bundle = reports::get_report_bundle(db, metadata.report_id).await?;
    if bundle.report.service_system_name != owner_system_name {
        return Err(ReportError::Forbidden(
            "Service token cannot upload archives for another service".to_string(),
        ));
    }
    if bundle.report.match_id != metadata.match_id {
        return Err(ReportError::Conflict("Match ID does not match".to_string()));
    }
    if bundle.report.record_tick != Some(metadata.record_tick) {
        return Err(ReportError::Conflict(
            "Record tick is missing or does not match".to_string(),
        ));
    }
    if bundle.report.recording_id.is_some()
        && bundle.report.recording_id != Some(metadata.recording_id)
    {
        return Err(ReportError::Conflict(
            "Recording ID does not match".to_string(),
        ));
    }
    if archive_binding_confirmed(&bundle.report)
        && bundle.report.archive_sha256.as_deref() != Some(metadata.sha256.as_str())
    {
        return Err(ReportError::Conflict(
            "A different archive is already confirmed".to_string(),
        ));
    }
    if !archive_binding_confirmed(&bundle.report) && bundle.report.archive_s3_key.is_some() {
        return Err(ReportError::Conflict(
            "Legacy archive binding requires manual verification".to_string(),
        ));
    }
    Ok(bundle)
}

async fn read_and_validate(
    body: Body,
    metadata: &ArchiveUploadMetadata,
) -> Result<ValidatedArchive, ReportError> {
    let temporary = NamedTempFile::new().map_err(|_| internal_error())?;
    let mut output = tokio::fs::File::from_std(temporary.reopen().map_err(|_| internal_error())?);
    let mut hasher = Sha256::new();
    let mut total_bytes = 0_u64;
    let read_result = tokio::time::timeout(
        std::time::Duration::from_secs(ARCHIVE_UPLOAD_TIMEOUT_SECS),
        async {
            let mut stream = body.into_data_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk
                    .map_err(|_| ReportError::BadRequest("Failed to read ZIP body".to_string()))?;
                total_bytes = total_bytes.saturating_add(chunk.len() as u64);
                if total_bytes > ARCHIVE_MAX_BYTES {
                    return Err(ReportError::PayloadTooLarge(
                        "ZIP exceeds the 256 MiB limit".to_string(),
                    ));
                }
                output
                    .write_all(&chunk)
                    .await
                    .map_err(|_| internal_error())?;
                hasher.update(&chunk);
            }
            output.flush().await.map_err(|_| internal_error())?;
            Ok(())
        },
    )
    .await;
    match read_result {
        Err(_) => {
            return Err(ReportError::Timeout(
                "ZIP upload exceeded the 120-second limit".to_string(),
            ));
        }
        Ok(Err(error)) => return Err(error),
        Ok(Ok(())) => {}
    }
    drop(output);

    if total_bytes == 0 {
        return Err(ReportError::BadRequest("ZIP body is empty".to_string()));
    }
    if total_bytes != metadata.content_length {
        return Err(ReportError::BadRequest(
            "Content-Length does not match the received body".to_string(),
        ));
    }
    let sha256 = format!("{:x}", hasher.finalize());
    if sha256 != metadata.sha256 {
        return Err(ReportError::BadRequest(
            "X-Archive-Sha256 does not match the received body".to_string(),
        ));
    }

    let validated = tokio::task::spawn_blocking(move || {
        validate_flashback_zip(&temporary)?;
        Ok::<NamedTempFile, ReportError>(temporary)
    })
    .await
    .map_err(|_| internal_error())??;
    Ok(ValidatedArchive {
        _file: validated,
        size_bytes: total_bytes,
        sha256,
    })
}

fn validate_flashback_zip(temporary: &NamedTempFile) -> Result<(), ReportError> {
    let mut file = temporary.reopen().map_err(|_| invalid_zip())?;
    file.seek(SeekFrom::Start(0)).map_err(|_| invalid_zip())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| invalid_zip())?;
    if archive.is_empty() || archive.len() > MAX_ZIP_ENTRIES {
        return Err(invalid_zip());
    }

    let mut names = HashSet::new();
    let mut metadata_bytes = None;
    let mut total_uncompressed = 0_u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|_| invalid_zip())?;
        let name = entry.name().to_string();
        if !valid_entry_name(&name) || !names.insert(name.clone()) {
            return Err(invalid_zip());
        }
        let declared_size = entry.size();
        if declared_size > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(ReportError::PayloadTooLarge(
                "ZIP entry exceeds the uncompressed size limit".to_string(),
            ));
        }
        let read_limit = declared_size.min(MAX_ENTRY_UNCOMPRESSED_BYTES) + 1;
        if name == "metadata.json" {
            if declared_size > MAX_METADATA_BYTES {
                return Err(ReportError::PayloadTooLarge(
                    "Flashback metadata exceeds the size limit".to_string(),
                ));
            }
            let mut bytes = Vec::new();
            entry
                .take(MAX_METADATA_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| invalid_zip())?;
            if bytes.len() as u64 > MAX_METADATA_BYTES {
                return Err(ReportError::PayloadTooLarge(
                    "Flashback metadata exceeds the size limit".to_string(),
                ));
            }
            if bytes.len() as u64 != declared_size {
                return Err(invalid_zip());
            }
            total_uncompressed = total_uncompressed.saturating_add(bytes.len() as u64);
            metadata_bytes = Some(bytes);
        } else {
            let copied = std::io::copy(&mut entry.take(read_limit), &mut std::io::sink())
                .map_err(|_| invalid_zip())?;
            if copied > declared_size || copied > MAX_ENTRY_UNCOMPRESSED_BYTES {
                return Err(invalid_zip());
            }
            total_uncompressed = total_uncompressed.saturating_add(copied);
        }
        if total_uncompressed > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(ReportError::PayloadTooLarge(
                "ZIP exceeds the total uncompressed size limit".to_string(),
            ));
        }
    }

    let metadata_bytes = metadata_bytes.ok_or_else(invalid_zip)?;
    let metadata: serde_json::Value =
        serde_json::from_slice(&metadata_bytes).map_err(|_| invalid_zip())?;
    let total_ticks = metadata
        .get("total_ticks")
        .and_then(|value| value.as_u64())
        .filter(|ticks| *ticks > 0 && *ticks <= i32::MAX as u64)
        .ok_or_else(invalid_zip)?;
    if metadata
        .get("distantHorizonPaths")
        .and_then(|value| value.as_object())
        .is_some_and(|paths| !paths.is_empty())
    {
        return Err(invalid_zip());
    }
    let chunks = metadata
        .get("chunks")
        .and_then(|value| value.as_object())
        .filter(|chunks| !chunks.is_empty())
        .ok_or_else(invalid_zip)?;
    let mut duration_sum = 0_u64;
    let mut chunk_durations = Vec::with_capacity(chunks.len());
    for (name, chunk) in chunks {
        if !valid_chunk_name(name) || !names.contains(name) {
            return Err(invalid_zip());
        }
        let duration = chunk
            .get("duration")
            .and_then(|value| value.as_u64())
            .filter(|duration| *duration > 0 && *duration <= i32::MAX as u64)
            .ok_or_else(invalid_zip)?;
        duration_sum = duration_sum.saturating_add(duration);
        if duration_sum > i32::MAX as u64 {
            return Err(invalid_zip());
        }
        chunk_durations.push((name.clone(), duration as i32));
    }
    if duration_sum != total_ticks {
        return Err(invalid_zip());
    }

    let mut used_cache_indices = HashSet::new();
    for (name, duration) in chunk_durations {
        let mut entry = archive.by_name(&name).map_err(|_| invalid_zip())?;
        validate_chunk_entry(&mut entry, duration, &mut used_cache_indices)?;
    }
    validate_cache_entries(&mut archive, &used_cache_indices)?;
    Ok(())
}

fn valid_entry_name(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') || name.contains('\\') {
        return false;
    }
    let parts = name.split('/').collect::<Vec<_>>();
    if parts
        .iter()
        .any(|part| part.is_empty() || *part == "." || *part == "..")
    {
        return false;
    }
    match parts.as_slice() {
        [_] => true,
        ["level_chunk_caches", _] => true,
        _ => false,
    }
}

fn valid_chunk_name(name: &str) -> bool {
    let Some(number) = name
        .strip_prefix('c')
        .and_then(|name| name.strip_suffix(".flashback"))
    else {
        return false;
    };
    !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
}

const FLASHBACK_MAGIC: i32 = -0x287F177C;
const MAX_ACTIONS: usize = 4096;
const MAX_ACTION_ID_BYTES: usize = 64 * 1024;
const CACHE_GROUP_SIZE: i32 = 10000;
const NEXT_TICK_SUFFIX: &str = "/next_tick";
const CACHE_CHUNK_SUFFIX: &str = "/level_chunk_cached";
const KNOWN_ACTIONS: [&str; 9] = [
    "flashback:action/level_chunk_cached",
    "flashback:action/configuration_packet",
    "flashback:action/create_local_player",
    "flashback:action/game_packet",
    "flashback:action/move_entities",
    "flashback:action/next_tick",
    "flashback:action/simple_voice_chat_sound_optional",
    "flashback:action/accurate_player_position",
    "flashback_neoforge_fixed:action/neoforge_registry_snapshot_v1_optional",
];

struct ActionHeader {
    ordinal_bytes: usize,
    id: String,
    payload_size: i32,
}

fn validate_chunk_entry<R: Read>(
    input: &mut zip::read::ZipFile<'_, R>,
    duration: i32,
    used_cache_indices: &mut HashSet<i32>,
) -> Result<(), ReportError> {
    if read_i32(input)? != FLASHBACK_MAGIC {
        return Err(invalid_zip());
    }
    let (count, _) = read_varint(input, None)?;
    if count < 0 || count as usize > MAX_ACTIONS {
        return Err(invalid_zip());
    }
    let mut action_ids = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (size, _) = read_varint(input, None)?;
        if size < 0 || size as usize > MAX_ACTION_ID_BYTES {
            return Err(invalid_zip());
        }
        let mut bytes = vec![0_u8; size as usize];
        input.read_exact(&mut bytes).map_err(|_| invalid_zip())?;
        let id = String::from_utf8(bytes).map_err(|_| invalid_zip())?;
        action_ids.push(id);
    }

    let snapshot_size = read_i32(input)?;
    if snapshot_size < 0 {
        return Err(invalid_zip());
    }
    let mut snapshot_remaining = snapshot_size as i64;
    while snapshot_remaining > 0 {
        let action = read_action_header(input, &action_ids, false)?.ok_or_else(invalid_zip)?;
        let action_bytes = action.ordinal_bytes as i64 + 4 + action.payload_size as i64;
        if action_bytes > snapshot_remaining {
            return Err(invalid_zip());
        }
        if action.id.ends_with(NEXT_TICK_SUFFIX) {
            return Err(invalid_zip());
        }
        validate_action_id(&action.id)?;
        read_action_payload(input, &action, used_cache_indices)?;
        snapshot_remaining -= action_bytes;
    }

    let mut next_ticks = 0_i32;
    loop {
        let Some(action) = read_action_header(input, &action_ids, true)? else {
            break;
        };
        validate_action_id(&action.id)?;
        let is_next_tick = action.id.ends_with(NEXT_TICK_SUFFIX);
        if is_next_tick && action.payload_size != 0 {
            return Err(invalid_zip());
        }
        read_action_payload(input, &action, used_cache_indices)?;
        if is_next_tick {
            next_ticks = next_ticks.checked_add(1).ok_or_else(invalid_zip)?;
        }
    }
    if next_ticks != duration {
        return Err(invalid_zip());
    }
    Ok(())
}

fn read_action_header<R: Read>(
    input: &mut R,
    action_ids: &[String],
    allow_eof: bool,
) -> Result<Option<ActionHeader>, ReportError> {
    let Some(first) = read_byte(input)? else {
        return if allow_eof {
            Ok(None)
        } else {
            Err(invalid_zip())
        };
    };
    let (ordinal, ordinal_bytes) = read_varint(input, Some(first))?;
    if ordinal < 0 || ordinal as usize >= action_ids.len() {
        return Err(invalid_zip());
    }
    let payload_size = read_i32(input)?;
    if payload_size < 0 {
        return Err(invalid_zip());
    }
    Ok(Some(ActionHeader {
        ordinal_bytes,
        id: action_ids[ordinal as usize].clone(),
        payload_size,
    }))
}

fn validate_action_id(id: &str) -> Result<(), ReportError> {
    if KNOWN_ACTIONS.contains(&id) || id.ends_with("optional") {
        Ok(())
    } else {
        Err(invalid_zip())
    }
}

fn read_action_payload<R: Read>(
    input: &mut R,
    action: &ActionHeader,
    used_cache_indices: &mut HashSet<i32>,
) -> Result<(), ReportError> {
    if action.id.ends_with(CACHE_CHUNK_SUFFIX) {
        read_cache_index(input, action.payload_size, used_cache_indices)
    } else {
        skip_payload(input, action.payload_size)
    }
}

fn read_cache_index<R: Read>(
    input: &mut R,
    payload_size: i32,
    used_cache_indices: &mut HashSet<i32>,
) -> Result<(), ReportError> {
    if !(0..=5).contains(&payload_size) {
        return Err(invalid_zip());
    }
    let mut bytes = vec![0_u8; payload_size as usize];
    input.read_exact(&mut bytes).map_err(|_| invalid_zip())?;
    let mut cursor = Cursor::new(bytes);
    let (index, _) = read_varint(&mut cursor, None)?;
    if index < 0 || cursor.position() != cursor.get_ref().len() as u64 {
        return Err(invalid_zip());
    }
    used_cache_indices.insert(index);
    Ok(())
}

fn skip_payload<R: Read>(input: &mut R, payload_size: i32) -> Result<(), ReportError> {
    if payload_size < 0 {
        return Err(invalid_zip());
    }
    let copied = std::io::copy(&mut input.take(payload_size as u64), &mut std::io::sink())
        .map_err(|_| invalid_zip())?;
    if copied != payload_size as u64 {
        return Err(invalid_zip());
    }
    Ok(())
}

fn validate_cache_entries<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    used_cache_indices: &HashSet<i32>,
) -> Result<(), ReportError> {
    if used_cache_indices.is_empty() {
        return Ok(());
    }
    let mut groups = used_cache_indices
        .iter()
        .map(|index| index / CACHE_GROUP_SIZE)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    groups.sort_unstable();
    let mut found = HashSet::new();
    for group in groups {
        let name = format!("level_chunk_caches/{group}");
        let mut entry = archive.by_name(&name).map_err(|_| invalid_zip())?;
        let mut record = 0_i32;
        loop {
            let Some(size) = read_i32_or_eof(&mut entry)? else {
                break;
            };
            if size <= 0 || record >= CACHE_GROUP_SIZE {
                return Err(invalid_zip());
            }
            let old_index = group as i64 * CACHE_GROUP_SIZE as i64 + record as i64;
            if old_index > i32::MAX as i64 {
                return Err(invalid_zip());
            }
            skip_payload(&mut entry, size)?;
            let old_index = old_index as i32;
            if used_cache_indices.contains(&old_index) {
                found.insert(old_index);
            }
            record += 1;
        }
    }
    if found != *used_cache_indices {
        return Err(invalid_zip());
    }
    Ok(())
}

fn read_i32<R: Read>(input: &mut R) -> Result<i32, ReportError> {
    let mut bytes = [0_u8; 4];
    input.read_exact(&mut bytes).map_err(|_| invalid_zip())?;
    Ok(i32::from_be_bytes(bytes))
}

fn read_i32_or_eof<R: Read>(input: &mut R) -> Result<Option<i32>, ReportError> {
    let Some(first) = read_byte(input)? else {
        return Ok(None);
    };
    let mut bytes = [0_u8; 4];
    bytes[0] = first;
    input
        .read_exact(&mut bytes[1..])
        .map_err(|_| invalid_zip())?;
    Ok(Some(i32::from_be_bytes(bytes)))
}

fn read_byte<R: Read>(input: &mut R) -> Result<Option<u8>, ReportError> {
    let mut byte = [0_u8; 1];
    let count = input.read(&mut byte).map_err(|_| invalid_zip())?;
    Ok((count == 1).then_some(byte[0]))
}

fn read_varint<R: Read>(input: &mut R, first: Option<u8>) -> Result<(i32, usize), ReportError> {
    let mut value = 0_u32;
    let mut current = first;
    for index in 0..5 {
        let next = match current.take() {
            Some(byte) => byte,
            None => read_byte(input)?.ok_or_else(invalid_zip)?,
        };
        if index == 4 && next & 0xF0 != 0 {
            return Err(invalid_zip());
        }
        value |= u32::from(next & 0x7F) << (index * 7);
        if next & 0x80 == 0 {
            return Ok((value as i32, index + 1));
        }
    }
    Err(invalid_zip())
}

async fn finalize_binding(
    db: &DatabaseConnection,
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    metadata: &ArchiveUploadMetadata,
    validated: &ValidatedArchive,
    key: &str,
    uploaded_here: bool,
) -> Result<ReportBundle, ReportError> {
    let now = chrono::Utc::now();
    let mut active = <PlayerReportActiveModel as Default>::default();
    active.recording_id = Set(Some(metadata.recording_id));
    active.archive_status = Set(ARCHIVE_READY.to_string());
    active.archive_error = Set(None);
    active.archive_s3_key = Set(Some(key.to_string()));
    active.archive_sha256 = Set(Some(validated.sha256.clone()));
    active.archive_size_bytes = Set(Some(validated.size_bytes as i64));
    active.archive_confirmed_at = Set(Some(now));
    active.archive_updated_at = Set(now);
    active.updated_at = Set(now);
    let recording_filter = Condition::any()
        .add(PlayerReportColumn::RecordingId.is_null())
        .add(PlayerReportColumn::RecordingId.eq(metadata.recording_id));
    let result = PlayerReport::update_many()
        .set(active)
        .filter(PlayerReportColumn::Id.eq(metadata.report_id))
        .filter(PlayerReportColumn::MatchId.eq(metadata.match_id))
        .filter(PlayerReportColumn::RecordTick.eq(metadata.record_tick))
        .filter(PlayerReportColumn::ArchiveConfirmedAt.is_null())
        .filter(PlayerReportColumn::ArchiveS3Key.is_null())
        .filter(recording_filter)
        .exec(db)
        .await;

    match result {
        Ok(result) if result.rows_affected == 1 => {
            reports::get_report_bundle(db, metadata.report_id).await
        }
        Ok(_) => {
            let current = reports::get_report_bundle(db, metadata.report_id).await?;
            if binding_matches(&current.report, metadata, validated, key) {
                return Ok(current);
            }
            cleanup_loser(s3, bucket, key, uploaded_here, &current.report).await;
            Err(ReportError::Conflict(
                "A different archive binding already won".to_string(),
            ))
        }
        Err(_) => {
            let current = reports::get_report_bundle(db, metadata.report_id)
                .await
                .map_err(|_| internal_error())?;
            if binding_matches(&current.report, metadata, validated, key) {
                return Ok(current);
            }
            cleanup_loser(s3, bucket, key, uploaded_here, &current.report).await;
            Err(internal_error())
        }
    }
}

fn binding_matches(
    report: &PlayerReportModel,
    metadata: &ArchiveUploadMetadata,
    validated: &ValidatedArchive,
    key: &str,
) -> bool {
    archive_binding_confirmed(report)
        && report.match_id == metadata.match_id
        && report.record_tick == Some(metadata.record_tick)
        && report.recording_id == Some(metadata.recording_id)
        && report.archive_sha256.as_deref() == Some(validated.sha256.as_str())
        && report.archive_size_bytes == Some(validated.size_bytes as i64)
        && report.archive_s3_key.as_deref() == Some(key)
}

async fn cleanup_loser(
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    key: &str,
    uploaded_here: bool,
    current: &PlayerReportModel,
) {
    if uploaded_here && current.archive_s3_key.as_deref() != Some(key) {
        let _ = s3.delete_object().bucket(bucket).key(key).send().await;
    }
}

fn archive_key(metadata: &ArchiveUploadMetadata) -> String {
    format!(
        "reports/{}/{}/{}.zip",
        metadata.report_id, metadata.recording_id, metadata.sha256
    )
}

fn invalid_zip() -> ReportError {
    ReportError::BadRequest("Invalid Flashback ZIP structure".to_string())
}

fn internal_error() -> ReportError {
    ReportError::Internal("Archive operation failed".to_string())
}

fn storage_error() -> ReportError {
    ReportError::Storage("Archive storage operation failed".to_string())
}
