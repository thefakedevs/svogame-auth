//! Private per-match telemetry. Only the game service may upload or retrieve this archive.
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read};
use std::time::Duration;

use axum::body::to_bytes;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use flate2::read::MultiGzDecoder;
use sea_orm::sea_query::OnConflict;
use sea_orm::{ActiveValue::Set, ColumnTrait, EntityTrait, QueryFilter, QuerySelect};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::handlers::{authorize_ingestion, database_error};
use crate::app::http::HttpError;
use crate::app::state::AppStateExtractor;
use crate::entities::{
    MetricMatch, MetricMatchPlayer, MetricMatchPlayerColumn, metric_match_positions as archive,
};

const MAX_DECODED: usize = 160 * 1024 * 1024;
const MAX_FRAME: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Frame {
    game_id: Uuid,
    timestamp_ms: i64,
    players: Vec<Sample>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sample {
    player_id: Uuid,
    team: String,
    dimension: String,
    x: f64,
    y: f64,
    z: f64,
    segment: Uuid,
    vehicle: Option<String>,
    vehicle_id: Option<Uuid>,
}

fn valid_key(key: &str) -> bool {
    key.len() <= 256
        && key.split_once(':').is_some_and(|(namespace, path)| {
            !namespace.is_empty() && !path.is_empty() && !path.contains(':')
        })
        && key
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-:/".contains(&c))
}

fn validate(
    data: &[u8],
    game: Uuid,
    start: i64,
    end: i64,
    participants: &HashSet<Uuid>,
) -> Result<(String, i64, i64), StatusCode> {
    let bad = StatusCode::UNPROCESSABLE_ENTITY;
    let mut input = BufReader::new(MultiGzDecoder::new(data));
    let mut line = Vec::new();
    let mut bytes = 0;
    let mut hash = Sha256::new();
    let mut previous = None;
    let mut frames = 0;
    let mut samples = 0;
    loop {
        line.clear();
        let size = input
            .by_ref()
            .take(MAX_FRAME as u64 + 1)
            .read_until(b'\n', &mut line)
            .map_err(|_| bad)?;
        if size == 0 {
            break;
        }
        bytes += size;
        if size > MAX_FRAME || bytes > MAX_DECODED {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        let row: Frame = serde_json::from_slice(&line).map_err(|_| bad)?;
        if row.game_id != game
            || !(start..=end).contains(&row.timestamp_ms)
            || previous.is_some_and(|t| t >= row.timestamp_ms)
            || row.players.is_empty()
        {
            return Err(bad);
        }
        let mut seen = HashSet::new();
        for p in row.players {
            if !participants.contains(&p.player_id)
                || !seen.insert(p.player_id)
                || !matches!(
                    p.team.as_str(),
                    "Attack" | "Defense" | "blue" | "red" | "green"
                )
                || !valid_key(&p.dimension)
                || p.segment.is_nil()
                || p.vehicle.is_some() != p.vehicle_id.is_some()
                || p.vehicle.as_deref().is_some_and(|k| !valid_key(k))
                || [p.x, p.y, p.z]
                    .iter()
                    .any(|v| !v.is_finite() || v.abs() > 30_000_000.0)
            {
                return Err(bad);
            }
            samples += 1;
        }
        previous = Some(row.timestamp_ms);
        frames += 1;
        hash.update(&line);
    }
    if frames == 0 {
        return Err(bad);
    }
    Ok((format!("{:x}", hash.finalize()), frames, samples))
}

pub(super) async fn upload(
    State(state): AppStateExtractor,
    Path(game_id): Path<Uuid>,
    headers: HeaderMap,
    request: Request,
) -> Result<StatusCode, Response> {
    let (cfg, db) = {
        let state = state.read().await;
        (state.config.metrics.clone(), state.db.clone())
    };
    authorize_ingestion(&headers, cfg.ingest_secret.as_deref())
        .map_err(IntoResponse::into_response)?;
    if headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        != Some("application/gzip")
    {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response());
    }
    let game = MetricMatch::find_by_id(game_id)
        .one(&db)
        .await
        .map_err(database_error)?
        .ok_or_else(|| HttpError::not_found("Unknown game").into_response())?;
    let end = game
        .end_timestamp_ms
        .ok_or_else(|| StatusCode::CONFLICT.into_response())?;
    let participants = MetricMatchPlayer::find()
        .select_only()
        .column(MetricMatchPlayerColumn::PlayerId)
        .filter(MetricMatchPlayerColumn::GameId.eq(game_id))
        .into_tuple::<Uuid>()
        .all(&db)
        .await
        .map_err(database_error)?
        .into_iter()
        .collect();
    let body = tokio::time::timeout(
        Duration::from_secs(cfg.upload_timeout_seconds),
        to_bytes(request.into_body(), cfg.upload_max_bytes),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT.into_response())?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE.into_response())?;
    let (payload, result) = tokio::task::spawn_blocking(move || {
        let result = validate(&body, game_id, game.start_timestamp_ms, end, &participants);
        (body, result)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?;
    let (sha, frames, samples) = result.map_err(IntoResponse::into_response)?;
    let count = archive::Entity::insert(archive::ActiveModel {
        game_id: Set(game_id),
        sha256: Set(sha.clone()),
        frames: Set(frames),
        samples: Set(samples),
        payload: Set(payload.to_vec()),
    })
    .on_conflict(
        OnConflict::column(archive::Column::GameId)
            .do_nothing()
            .to_owned(),
    )
    .exec_without_returning(&db)
    .await
    .map_err(database_error)?;
    if count > 0 {
        tracing::info!(%game_id, frames, samples, "Saved player positions");
        return Ok(StatusCode::CREATED);
    }
    let saved = archive::Entity::find_by_id(game_id)
        .select_only()
        .column(archive::Column::Sha256)
        .into_tuple::<String>()
        .one(&db)
        .await
        .map_err(database_error)?;
    Ok(if saved.as_ref() == Some(&sha) {
        StatusCode::OK
    } else {
        StatusCode::CONFLICT
    })
}

pub(super) async fn download(
    State(state): AppStateExtractor,
    Path(game_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let db = {
        let state = state.read().await;
        authorize_ingestion(&headers, state.config.metrics.ingest_secret.as_deref())
            .map_err(IntoResponse::into_response)?;
        state.db.clone()
    };
    let row = archive::Entity::find_by_id(game_id)
        .one(&db)
        .await
        .map_err(database_error)?
        .ok_or_else(|| StatusCode::NOT_FOUND.into_response())?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/gzip"),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        row.payload,
    )
        .into_response())
}
