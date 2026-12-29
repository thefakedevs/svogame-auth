mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use auth::entities::{
    MetricDiscordOutbox, MetricDiscordOutboxActiveModel, MetricIngestion, MetricIngestionColumn,
    MetricMatch, UserActiveModel,
};
use auth::services::metrics::discord::process_next_delivery;
use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use chrono::{Duration, Utc};
use common::TestApp;
use reqwest::StatusCode;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter,
};
use serde_json::Value;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use uuid::Uuid;

const GAME: &str = "10000000-0000-0000-0000-000000000001";
const MULTIPART_GAME: &str = "10000000-0000-0000-0000-000000000002";
const INCOMPLETE_GAME: &str = "10000000-0000-0000-0000-000000000003";
const INVALID_GAME: &str = "10000000-0000-0000-0000-000000000004";
const A: &str = "20000000-0000-0000-0000-000000000001";
const B: &str = "20000000-0000-0000-0000-000000000002";
const C: &str = "20000000-0000-0000-0000-000000000003";
const D: &str = "20000000-0000-0000-0000-000000000004";
const SECRET: &str = "test-metrics-secret";

fn gzip(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut output = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    output.write_all(data).unwrap();
    output.finish().unwrap()
}

#[tokio::test]
async fn private_position_archives_are_validated_and_idempotent() {
    let app = TestApp::spawn().await;
    let path = app.url(&format!("/api/metrics/positions/{GAME}"));
    let frame = serde_json::json!({
        "gameId": GAME, "timestampMs": 1_700_000_001_000_i64,
        "players":[{"playerId":A, "team":"Attack", "dimension":"minecraft:overworld",
        "x":0.5,"y":-60.0,"z":715.25,"segment":B}]
    });
    let payload = gzip(frame.to_string().as_bytes());
    let upload = |bytes: Vec<u8>| {
        app.client
            .post(&path)
            .bearer_auth(SECRET)
            .header("content-type", "application/gzip")
            .body(bytes)
    };
    assert_eq!(
        app.client.get(&path).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.client
            .post(&path)
            .body(payload.clone())
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        upload(payload.clone()).send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        upload_raw(&app, GAME, &complete_timeline(GAME), SECRET)
            .await
            .status(),
        StatusCode::CREATED
    );
    let mut duplicate = frame.clone();
    duplicate["players"]
        .as_array_mut()
        .unwrap()
        .push(frame["players"][0].clone());
    let mut outside = frame.clone();
    outside["timestampMs"] = serde_json::json!(0);
    let mut invalid_player = frame.clone();
    invalid_player["players"][0]["playerId"] = serde_json::json!(D);
    for bad in [
        vec![1, 2],
        gzip(duplicate.to_string().as_bytes()),
        gzip(outside.to_string().as_bytes()),
        gzip(invalid_player.to_string().as_bytes()),
        gzip(format!("{frame}\n{frame}").as_bytes()),
        payload[..payload.len() - 1].to_vec(),
    ] {
        assert_eq!(
            upload(bad).send().await.unwrap().status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    for status in [StatusCode::CREATED, StatusCode::OK] {
        assert_eq!(
            upload(payload.clone()).send().await.unwrap().status(),
            status
        );
    }
    let mut changed = frame;
    changed["players"][0]["x"] = serde_json::json!(5);
    assert_eq!(
        upload(gzip(changed.to_string().as_bytes()))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    let download = app
        .client
        .get(&path)
        .bearer_auth(SECRET)
        .send()
        .await
        .unwrap();
    assert_eq!(download.status(), StatusCode::OK);
    assert_eq!(download.headers()["cache-control"], "private, no-store");
    assert_eq!(download.bytes().await.unwrap().as_ref(), payload.as_slice());
    assert_eq!(
        app.client.get(&path).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
#[ignore = "set SVO_POSITION_PROBE to the isolated demo output directory"]
async fn real_match_positions_round_trip() {
    let dir = std::path::PathBuf::from(std::env::var("SVO_POSITION_PROBE").unwrap());
    let timeline = std::fs::read_to_string(dir.join("timeline.ndjson")).unwrap();
    let payload = std::fs::read(dir.join("positions.ndjson.gz")).unwrap();
    let first: Value = serde_json::from_str(timeline.lines().next().unwrap()).unwrap();
    let id = first["gameId"].as_str().unwrap();
    let app = TestApp::spawn().await;
    assert_eq!(
        upload_raw(&app, id, &timeline, SECRET).await.status(),
        StatusCode::CREATED
    );
    let path = app.url(&format!("/api/metrics/positions/{id}"));
    let response = app
        .client
        .post(&path)
        .bearer_auth(SECRET)
        .header("content-type", "application/gzip")
        .body(payload.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let download = app
        .client
        .get(&path)
        .bearer_auth(SECRET)
        .send()
        .await
        .unwrap();
    assert_eq!(download.bytes().await.unwrap().as_ref(), payload.as_slice());
}

#[tokio::test]
async fn metrics_pipeline_is_authenticated_transactional_idempotent_and_queryable() {
    let app = TestApp::spawn().await;
    let timeline = complete_timeline(GAME);

    let unauthorized = app
        .client
        .post(app.url(&format!("/api/metrics/timeline/{GAME}")))
        .header(reqwest::header::CONTENT_TYPE, "application/x-ndjson")
        .body(timeline.clone())
        .send()
        .await
        .expect("send unauthorized ingestion");
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

    let created = upload_raw(&app, GAME, &timeline, SECRET).await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created_body: Value = created.json().await.expect("created JSON");
    assert_eq!(created_body["status"], "processed");
    assert_eq!(created_body["playersProcessed"], 3);
    assert!(created_body.get("warnings").is_none());

    let duplicate = upload_raw(&app, GAME, &timeline, SECRET).await;
    assert_eq!(duplicate.status(), StatusCode::OK);
    let duplicate_body: Value = duplicate.json().await.expect("duplicate JSON");
    assert_eq!(duplicate_body["status"], "duplicate");

    let conflict = upload_raw(&app, GAME, &format!("{timeline}\n"), SECRET).await;
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
    assert_eq!(
        MetricIngestion::find()
            .filter(
                MetricIngestionColumn::GameId
                    .eq(Uuid::parse_str(GAME).expect("valid fixture game UUID")),
            )
            .count(&app.db)
            .await
            .expect("count ingestion"),
        1
    );

    let match_response = app
        .get_without_auth(&format!("/api/metrics/matches/{GAME}"))
        .await;
    assert_eq!(match_response.status(), StatusCode::OK);
    let match_body: Value = match_response.json().await.expect("match JSON");
    assert_eq!(match_body["map"], "integration-map");
    assert_eq!(match_body["durationMs"], 60_000);
    assert!(match_body.get("warnings").is_none());
    assert_eq!(match_body["players"].as_array().map(Vec::len), Some(3));
    let player_a = match_body["players"]
        .as_array()
        .and_then(|players| players.iter().find(|player| player["playerId"] == A))
        .expect("player A in match");
    assert_eq!(player_a["kills"], 1);
    assert_eq!(player_a["vehicleDestructions"], 1);
    let player_c = match_body["players"]
        .as_array()
        .and_then(|players| players.iter().find(|player| player["playerId"] == C))
        .expect("player C in match");
    assert_eq!(player_c["assists"], 1);

    let exact_player = app
        .get_without_auth(&format!("/api/metrics/matches/{GAME}/players/{A}"))
        .await;
    assert_eq!(exact_player.status(), StatusCode::OK);

    let profile = app
        .get_without_auth(&format!("/api/metrics/players/{A}"))
        .await;
    assert_eq!(profile.status(), StatusCode::OK);
    let profile_body: Value = profile.json().await.expect("profile JSON");
    assert_eq!(profile_body["nickname"], "Alpha");

    let stats = app
        .get_without_auth(&format!(
            "/api/metrics/players/{A}/stats?from=2023-01-01T00%3A00%3A00Z&to=2030-01-01T00%3A00%3A00Z"
        ))
        .await;
    assert_eq!(stats.status(), StatusCode::OK);
    let stats_body: Value = stats.json().await.expect("stats JSON");
    assert_eq!(stats_body["matchesPlayed"], 1);
    assert_eq!(stats_body["wins"], 1);

    let matches = app
        .get_without_auth(&format!(
            "/api/metrics/players/{A}/matches?limit=1&offset=0"
        ))
        .await;
    assert_eq!(matches.status(), StatusCode::OK);
    let matches_body: Value = matches.json().await.expect("matches JSON");
    assert_eq!(matches_body["pagination"]["total"], 1);
    assert_eq!(matches_body["matches"][0]["winningTeam"], "Attack");
    assert_eq!(matches_body["matches"][0]["teamWon"], true);

    UserActiveModel {
        id: Set(Uuid::parse_str(A).expect("valid player UUID")),
        discord_id: Set("leaderboard-current-name".to_string()),
        username: Set("CurrentAlpha".to_string()),
        avatar_url: Set(None),
        email: Set(None),
        auth_epoch: Set(0),
        is_active: Set(true),
        is_superuser: Set(false),
        squad_id: Set(None),
        deactivation_reason: Set(None),
        last_login_at: Set(Utc::now()),
        created_at: Set(Utc::now()),
    }
    .insert(&app.db)
    .await
    .expect("insert authoritative backend nickname");

    let leaderboard_page_1 = app
        .get_without_auth("/api/metrics/leaderboard?metric=kills&limit=1&offset=0")
        .await;
    assert_eq!(leaderboard_page_1.status(), StatusCode::OK);
    let page_1: Value = leaderboard_page_1.json().await.expect("leaderboard page 1");
    assert_eq!(page_1["entries"][0]["rank"], 1);
    assert_eq!(page_1["entries"][0]["playerId"], A);
    assert_eq!(page_1["entries"][0]["nickname"], "CurrentAlpha");
    assert_eq!(page_1["pagination"]["total"], 3);
    let leaderboard_page_2 = app
        .get_without_auth("/api/metrics/leaderboard?metric=kills&limit=1&offset=1")
        .await;
    let page_2: Value = leaderboard_page_2.json().await.expect("leaderboard page 2");
    assert_eq!(page_2["entries"][0]["rank"], 2);
    assert_eq!(page_2["entries"][0]["playerId"], C);

    let matches_played_leaderboard = app
        .get_without_auth("/api/metrics/leaderboard?metric=matches_played&limit=10")
        .await;
    assert_eq!(matches_played_leaderboard.status(), StatusCode::OK);
    let matches_played: Value = matches_played_leaderboard
        .json()
        .await
        .expect("matches played leaderboard JSON");
    assert_eq!(matches_played["metric"], "matches_played");
    assert_eq!(matches_played["entries"][0]["metricValue"], 1.0);
    assert_eq!(matches_played["entries"][0]["matchesPlayed"], 1);

    let outbox =
        MetricDiscordOutbox::find_by_id(Uuid::parse_str(GAME).expect("valid fixture game UUID"))
            .one(&app.db)
            .await
            .expect("query outbox")
            .expect("outbox row");
    assert_eq!(outbox.status, "pending");
    assert!(
        !process_next_delivery(&app.db, &app.config.discord, &app.config.metrics)
            .await
            .expect("disabled Discord worker")
    );
    let (discord_api_url, discord_mock, _discord_task) = spawn_discord_mock().await;
    let mut discord_config = app.config.discord.clone();
    discord_config.api_base_url = discord_api_url;
    discord_config.bot_token = Some("test-bot-token".to_string());
    let mut metrics_config = app.config.metrics.clone();
    metrics_config.discord_channel_id = Some("metrics-channel".to_string());
    assert!(
        process_next_delivery(&app.db, &discord_config, &metrics_config)
            .await
            .expect("first Discord delivery attempt")
    );
    let first_attempt =
        MetricDiscordOutbox::find_by_id(Uuid::parse_str(GAME).expect("valid fixture game UUID"))
            .one(&app.db)
            .await
            .expect("query first Discord attempt")
            .expect("first Discord outbox row");
    assert_eq!(first_attempt.status, "retry");
    assert_eq!(first_attempt.attempt_count, 1);
    let mut due: MetricDiscordOutboxActiveModel = first_attempt.into();
    due.next_attempt_at = Set(Utc::now() - Duration::seconds(1));
    due.update(&app.db).await.expect("make Discord retry due");
    assert!(
        process_next_delivery(&app.db, &discord_config, &metrics_config)
            .await
            .expect("second Discord delivery attempt")
    );
    let delivered =
        MetricDiscordOutbox::find_by_id(Uuid::parse_str(GAME).expect("valid fixture game UUID"))
            .one(&app.db)
            .await
            .expect("query delivered Discord row")
            .expect("delivered Discord outbox row");
    assert_eq!(delivered.status, "delivered");
    assert_eq!(delivered.attempt_count, 2);
    assert_eq!(delivered.discord_message_id.as_deref(), Some("message-1"));
    let payloads = discord_mock.payloads.lock().await;
    assert_eq!(payloads.len(), 2);
    assert_eq!(payloads[0]["nonce"], payloads[1]["nonce"]);
    assert_eq!(payloads[0]["enforce_nonce"], true);
    let embeds = payloads[1]["embeds"].as_array().expect("Discord embeds");
    assert_eq!(embeds.len(), 2);
    assert_eq!(embeds[0]["title"], "🎮 Статистика игры");
    assert_eq!(embeds[0]["color"], 3_447_003);
    assert_eq!(embeds[0]["fields"].as_array().map(Vec::len), Some(3));
    assert_eq!(embeds[0]["fields"][0]["name"], "🏆 🔴 Атака");
    assert_eq!(embeds[0]["fields"][1]["name"], "🔵 Защита");
    assert_eq!(embeds[0]["fields"][2]["name"], "📊 Особые достижения");
    assert_eq!(embeds[1]["color"], 0x005ed5);
    assert_eq!(
        embeds[1]["author"]["name"],
        "Спонсор сервера: lifehosting.pro"
    );
    drop(payloads);

    let multipart = app
        .post_multipart(
            &format!("/api/metrics/timeline/{MULTIPART_GAME}"),
            SECRET,
            "timeline.ndjson",
            "application/x-ndjson",
            complete_timeline(MULTIPART_GAME).into_bytes(),
        )
        .await;
    assert_eq!(multipart.status(), StatusCode::CREATED);

    let incomplete = upload_raw(
        &app,
        INCOMPLETE_GAME,
        &incomplete_timeline(INCOMPLETE_GAME),
        SECRET,
    )
    .await;
    assert_eq!(incomplete.status(), StatusCode::CREATED);
    let incomplete_body: Value = incomplete.json().await.expect("incomplete JSON");
    assert_eq!(incomplete_body["status"], "incomplete");
    let incomplete_stats = app
        .get_without_auth(&format!("/api/metrics/players/{D}/stats"))
        .await;
    let incomplete_stats: Value = incomplete_stats
        .json()
        .await
        .expect("incomplete player stats JSON");
    assert_eq!(incomplete_stats["matchesPlayed"], 0);

    let invalid = upload_raw(
        &app,
        INVALID_GAME,
        &format!(
            "{}\nnot-json",
            game_started(INVALID_GAME, 1_700_000_000_000)
        ),
        SECRET,
    )
    .await;
    assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        MetricIngestion::find()
            .filter(
                MetricIngestionColumn::GameId
                    .eq(Uuid::parse_str(INVALID_GAME).expect("valid fixture game UUID")),
            )
            .one(&app.db)
            .await
            .expect("query invalid ingestion")
            .is_none()
    );

    let invalid_metric = app
        .get_without_auth("/api/metrics/leaderboard?metric=unknown")
        .await;
    assert_eq!(invalid_metric.status(), StatusCode::BAD_REQUEST);
    let invalid_period = app
        .get_without_auth(
            "/api/metrics/leaderboard?from=2030-01-01T00%3A00%3A00Z&to=2020-01-01T00%3A00%3A00Z",
        )
        .await;
    assert_eq!(invalid_period.status(), StatusCode::BAD_REQUEST);
}

async fn upload_raw(app: &TestApp, game_id: &str, body: &str, secret: &str) -> reqwest::Response {
    app.client
        .post(app.url(&format!("/api/metrics/timeline/{game_id}")))
        .header(reqwest::header::CONTENT_TYPE, "application/x-ndjson")
        .header(reqwest::header::AUTHORIZATION, secret)
        .body(body.to_string())
        .send()
        .await
        .expect("send metric timeline")
}

#[tokio::test]
async fn manual_finish_is_published_once_and_cancelled_games_are_not_queued() {
    let app = TestApp::spawn().await;
    let start = 1_700_000_000_000_i64;
    for (id, mode, team, winner, reason) in [
        (GAME, "trigger", "blue", Some("blue"), "manual"),
        (MULTIPART_GAME, "ctf", "Attack", None, "cancelled"),
        (
            INCOMPLETE_GAME,
            "extraction",
            "solo_20000000",
            None,
            "cancelled",
        ),
    ] {
        let scores = if mode == "trigger" {
            serde_json::json!({"blue":0, "red":8, "green":0})
        } else {
            serde_json::json!({})
        };
        let timeline = [
            serde_json::json!({
                "type":"game_started", "timestampMs":start, "gameId":id,
                "map":"integration-map", "modeId":mode
            })
            .to_string(),
            join(A, "Alpha", team, start + 1),
            serde_json::json!({
                "type":"game_ended", "timestampMs":start + 2000, "gameId":id,
                "winningTeam":winner, "reason":reason, "scores":scores
            })
            .to_string(),
        ]
        .join("\n");
        for expected in [StatusCode::CREATED, StatusCode::OK] {
            let response = upload_raw(&app, id, &timeline, SECRET).await;
            assert_eq!(response.status(), expected, "{mode}");
        }
        let key = Uuid::parse_str(id).unwrap();
        let result = MetricMatch::find_by_id(key)
            .one(&app.db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.end_reason.as_deref(), Some(reason));
        assert_eq!(result.winning_team.as_deref(), winner);
        let notice = MetricDiscordOutbox::find_by_id(key)
            .one(&app.db)
            .await
            .unwrap();
        if reason == "cancelled" {
            assert_eq!(result.status, "cancelled");
            assert!(notice.is_none(), "{mode}");
        } else {
            assert_eq!(result.status, "completed");
            let embeds: Value = serde_json::from_str(&notice.unwrap().description).unwrap();
            assert_eq!(embeds[0]["title"], "🎮 Статистика игры · Trigger");
            assert_eq!(embeds[0]["fields"][0]["name"], "🏆 🔵 Синие · 0");
            assert_eq!(embeds[0]["fields"][1]["name"], "🔴 Красные · 8");
            assert_eq!(embeds[0]["fields"][1]["value"], "Нет игроков");
        }
    }
    assert_eq!(MetricDiscordOutbox::find().count(&app.db).await.unwrap(), 1);
}

#[tokio::test]
async fn trigger_result_and_zone_times_survive_ingestion_and_repeated_upload() {
    let app = TestApp::spawn().await;
    let start = 1_700_000_000_000_i64;
    let snapshot = serde_json::json!({
        "type":"trigger_presence", "timestampMs":start + 20000, "ticks":400,
        "players":{ (A):{"blue":{"triggerTicks":267,"outerTicks":133}}, (C):{"green":{"triggerTicks":0,"outerTicks":140}} }
    }).to_string();
    let timeline = [
        serde_json::json!({"type":"game_started", "timestampMs":start, "gameId":GAME, "map":"trigger-test", "modeId":"trigger"}).to_string(),
        join(A, "Alpha", "blue", start + 1),
        join(B, "Bravo", "red", start + 2),
        join(C, "Charlie", "green", start + 3),
        join(D, "Observer", "Spectators", start + 4),
        snapshot.clone(), snapshot,
        serde_json::json!({"type":"game_ended", "timestampMs":start + 21000, "gameId":GAME, "winningTeam":"blue", "reason":"timeout", "scores":{"red":2,"blue":6,"green":1}}).to_string(),
    ].join("\n");
    assert_eq!(
        upload_raw(&app, GAME, &timeline, SECRET).await.status(),
        StatusCode::CREATED
    );
    assert_eq!(
        upload_raw(&app, GAME, &timeline, SECRET).await.status(),
        StatusCode::OK
    );
    let read = async |url: String| {
        let response = app.get_without_auth(&url).await;
        assert_eq!(response.status(), StatusCode::OK, "{url}");
        response.json::<Value>().await.expect("metrics JSON")
    };
    let details = read(format!("/api/metrics/matches/{GAME}")).await;
    assert_eq!(details["modeId"], "trigger");
    assert_eq!(details["endReason"], "timeout");
    assert_eq!(details["winningTeam"], "blue");
    assert_eq!(details["scores"]["green"], 1);
    assert_eq!(details["players"].as_array().unwrap().len(), 3);
    let stats = read(format!("/api/metrics/players/{A}/stats")).await;
    assert_eq!(stats["triggerTimeMs"], 13_350);
    assert_eq!(stats["outerZoneTimeMs"], 6_650);
    assert_eq!(stats["wins"], 1);
    let green = read(format!("/api/metrics/matches/{GAME}/players/{C}")).await;
    assert_eq!(green["triggerTimeMs"], 0);
    assert_eq!(green["outerZoneTimeMs"], 7_000);
    let history = read(format!("/api/metrics/players/{B}/matches")).await;
    assert_eq!(history["matches"][0]["modeId"], "trigger");
    assert_eq!(history["matches"][0]["scores"]["blue"], 6);
    assert_eq!(history["matches"][0]["teamWon"], false);
}

#[tokio::test]
async fn vehicle_losses_and_drone_kills_are_separate_from_player_kills() {
    let app = TestApp::spawn().await;
    let start = 1_700_000_000_000_i64;
    let destroyed = |id: &str, kind: &str, owner: &str, tick: i64| {
        serde_json::json!({
            "type":"vehicle_destroyed", "timestampMs":start + tick,
            "vehicleId":"probe:vehicle", "vehicleEntityId":id, "vehicleType":kind,
            "vehicleMaxHealth":20.0, "attackerId":A, "vehicleOwnerId":owner,
            "finalDamage":20.0, "source":{"type":"projectile_hit"},
            "isTeamKill":owner == C
        })
        .to_string()
    };
    let timeline = [
        game_started(GAME, start),
        join(A, "Alpha", "Attack", start + 1),
        join(B, "Bravo", "Defense", start + 2),
        join(C, "Charlie", "Attack", start + 3),
        destroyed("aircraft", "HELICOPTER", B, 10),
        destroyed("drone", "DRONE", B, 11),
        destroyed("drone", "DRONE", B, 12),
        destroyed("friendly", "DRONE", C, 13),
        destroyed("own", "DRONE", A, 14),
        serde_json::json!({
            "type":"player_death","timestampMs":start + 20,"victimId":B,"killerId":A,
            "totalDamage":20.0,"source":{"type":"superbwarfare:air_crash"}
        })
        .to_string(),
        serde_json::json!({
            "type":"game_ended","timestampMs":start + 60000,"gameId":GAME,"winningTeam":"Attack"
        })
        .to_string(),
    ]
    .join("\n");
    for status in [StatusCode::CREATED, StatusCode::OK] {
        let response = upload_raw(&app, GAME, &timeline, SECRET).await;
        assert_eq!(
            response.status(),
            status,
            "{}",
            response.text().await.unwrap()
        );
    }
    for endpoint in [
        format!("/api/metrics/matches/{GAME}/players/{A}"),
        format!("/api/metrics/players/{A}/stats"),
    ] {
        let stats = app
            .get_without_auth(&endpoint)
            .await
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(stats["kills"], 1);
        assert_eq!(stats["vehicleDestructions"], 2);
        assert_eq!(stats["vehicleKillsByType"]["DRONE"], 1);
        assert_eq!(stats["vehicleKillsByType"]["HELICOPTER"], 1);
        assert_eq!(stats["vehicleTeamkills"], 1);
        assert_eq!(stats["vehiclesLost"], 1);
    }
}

#[tokio::test]
async fn existing_ctf_data_survives_trigger_upgrade_and_repeated_startup() {
    use auth::services::metrics_migration::CreateMetricsTables;
    use sea_orm::{ConnectionTrait, DbBackend};
    use sea_orm_migration::{MigrationTrait, SchemaManager};
    let app = TestApp::spawn().await;
    assert_eq!(app.db.get_database_backend(), DbBackend::Sqlite);
    let response = upload_raw(&app, GAME, &complete_timeline(GAME), SECRET).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    // Reproduce the old schema inside this test's throwaway SQLite database.
    for (table, column) in [
        ("metric_match", "mode_id"),
        ("metric_match", "scores"),
        ("metric_match", "end_reason"),
        ("metric_player_match_stat", "trigger_time_ms"),
        ("metric_player_match_stat", "outer_zone_time_ms"),
    ] {
        app.db
            .execute_unprepared(&format!("ALTER TABLE {table} DROP COLUMN {column}"))
            .await
            .unwrap();
    }
    let schema = SchemaManager::new(&app.db);
    for _ in 0..2 {
        CreateMetricsTables.up(&schema).await.unwrap();
    }
    let old = app
        .get_without_auth(&format!("/api/metrics/matches/{GAME}"))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(old["winningTeam"], "Attack");
    assert!(old["scores"].is_null());
    let stats = app
        .get_without_auth(&format!("/api/metrics/players/{A}/stats"))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(stats["wins"], 1);
    assert!(stats["triggerTimeMs"].is_null());
    assert!(stats["outerZoneTimeMs"].is_null());
}

#[tokio::test]
#[ignore = "requires an integrated game-suite trigger demo capture"]
async fn replay_neoforge_trigger_capture() {
    let path = std::env::var("SVO_TRIGGER_NDJSON").unwrap();
    let data = std::fs::read_to_string(path).unwrap();
    let events: Vec<Value> = data
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let id = events.first().unwrap()["gameId"].as_str().unwrap();
    let last = events.last().unwrap();
    let player = events
        .iter()
        .find(|e| e["nickname"] == "SvoPackDemo")
        .unwrap()["playerId"]
        .as_str()
        .unwrap();
    let stats = &events
        .iter()
        .rev()
        .find(|e| e["type"] == "trigger_presence")
        .unwrap()["players"][player];
    let ms = |key: &str| {
        stats
            .as_object()
            .unwrap()
            .values()
            .map(|side| side[key].as_i64().unwrap() * 50)
            .sum::<i64>()
    };
    let app = TestApp::spawn().await;
    for status in [StatusCode::CREATED, StatusCode::OK] {
        let response = upload_raw(&app, id, &data, SECRET).await;
        assert_eq!(
            response.status(),
            status,
            "{}",
            response.text().await.unwrap()
        );
    }
    let result = app
        .get_without_auth(&format!("/api/metrics/matches/{id}"))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(result["modeId"], "trigger");
    assert_eq!(result["scores"], last["scores"]);
    assert_eq!(result["winningTeam"], last["winningTeam"]);
    let read = app
        .get_without_auth(&format!("/api/metrics/players/{player}/stats"))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(read["triggerTimeMs"], ms("triggerTicks"));
    assert_eq!(read["outerZoneTimeMs"], ms("outerTicks"));
}

#[tokio::test]
#[ignore = "requires a local MetricsProbe combat match capture"]
async fn replay_neoforge_combat_capture() {
    let data = std::fs::read_to_string(std::env::var("SVO_COMBAT_NDJSON").unwrap()).unwrap();
    let events: Vec<Value> = data
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let id = events.first().unwrap()["gameId"].as_str().unwrap();
    let player = events
        .iter()
        .find(|e| e["nickname"] == "PilotBlue")
        .unwrap()["playerId"]
        .as_str()
        .unwrap();
    let count = |kind: &str, field: &str| {
        events
            .iter()
            .filter(|e| e["type"] == kind && e[field] == player)
            .count()
    };
    let frags = count("player_death", "killerId");
    let vehicles: Vec<_> = events
        .iter()
        .filter(|e| {
            e["type"] == "vehicle_destroyed" && e["attackerId"] == player && e["isTeamKill"] != true
        })
        .collect();
    let drones = vehicles
        .iter()
        .filter(|e| e["vehicleType"] == "DRONE")
        .count();
    assert!(frags >= 2 && drones >= 6 && vehicles.len() >= drones + 2);
    let app = TestApp::spawn().await;
    for status in [StatusCode::CREATED, StatusCode::OK] {
        let response = upload_raw(&app, id, &data, SECRET).await;
        assert_eq!(
            response.status(),
            status,
            "{}",
            response.text().await.unwrap()
        );
    }
    let read = async |url: String| {
        let response = app.get_without_auth(&url).await;
        assert_eq!(response.status(), StatusCode::OK, "{url}");
        response.json::<Value>().await.expect("metrics JSON")
    };
    let details = read(format!("/api/metrics/matches/{id}")).await;
    let stats = read(format!("/api/metrics/players/{player}/stats")).await;
    let history = read(format!("/api/metrics/players/{player}/matches")).await;
    let board =
        read("/api/metrics/leaderboard?metric=vehicle_destructions&period=all".to_owned()).await;
    let combatant = details["players"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["playerId"] == player)
        .unwrap();
    for values in [combatant, &stats] {
        assert_eq!(values["kills"], frags);
        assert_eq!(values["vehicleDestructions"], vehicles.len());
        assert_eq!(values["vehicleKillsByType"]["DRONE"], drones);
    }
    assert_eq!(history["matches"][0]["gameId"], id);
    assert_eq!(board["entries"][0]["vehicleDestructions"], vehicles.len());
    println!(
        "METRICS_CAPTURE {}",
        serde_json::json!({
            "match":details, "stats":stats, "history":history, "board":board
        })
    );
}

fn complete_timeline(game_id: &str) -> String {
    let start = 1_700_000_000_000_i64;
    [
        game_started(game_id, start),
        join(A, "Alpha", "Attack", start + 1),
        join(B, "Bravo", "Defense", start + 2),
        join(C, "Charlie", "Attack", start + 3),
        damage(B, A, 70.0, start + 10),
        damage(B, C, 30.0, start + 11),
        format!(
            r#"{{"type":"player_death","timestampMs":{},"victimId":"{B}","killerId":"{A}","totalDamage":100.0,"source":{{"type":"tacz:gun","weaponId":"tacz:m4a1"}}}}"#,
            start + 12
        ),
        format!(
            r#"{{"type":"vehicle_destroyed","timestampMs":{},"vehicleId":"vvp:car","vehicleEntityId":"vehicle-1","vehicleType":"CAR","vehicleMaxHealth":100.0,"attackerId":"{A}","vehicleOwnerId":"{B}","finalDamage":100.0,"source":{{"type":"gunfire","weaponId":"gun"}},"isTeamKill":false}}"#,
            start + 13
        ),
        format!(
            r#"{{"type":"game_ended","timestampMs":{},"gameId":"{game_id}","winningTeam":"Attack"}}"#,
            start + 60_000
        ),
    ]
    .join("\n")
}

fn incomplete_timeline(game_id: &str) -> String {
    [
        game_started(game_id, 1_700_100_000_000),
        join(D, "Delta", "Attack", 1_700_100_000_001),
    ]
    .join("\n")
}

fn game_started(game_id: &str, timestamp: i64) -> String {
    format!(
        r#"{{"type":"game_started","timestampMs":{timestamp},"gameId":"{game_id}","map":"integration-map"}}"#
    )
}

fn join(player_id: &str, nickname: &str, team: &str, timestamp: i64) -> String {
    format!(
        r#"{{"type":"player_joined","timestampMs":{timestamp},"playerId":"{player_id}","nickname":"{nickname}","team":"{team}"}}"#
    )
}

fn damage(victim_id: &str, attacker_id: &str, damage: f64, timestamp: i64) -> String {
    format!(
        r#"{{"type":"player_damage","timestampMs":{timestamp},"victimId":"{victim_id}","attackerId":"{attacker_id}","damage":{damage},"source":{{"type":"tacz:gun","weaponId":"tacz:m4a1"}},"headshot":false}}"#
    )
}

#[derive(Clone, Default)]
struct DiscordMock {
    calls: Arc<AtomicUsize>,
    payloads: Arc<Mutex<Vec<Value>>>,
}

async fn spawn_discord_mock() -> (String, DiscordMock, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind Discord mock");
    let address = listener.local_addr().expect("Discord mock address");
    let state = DiscordMock::default();
    let app = Router::new()
        .route("/channels/{channel_id}/messages", post(discord_message))
        .with_state(state.clone());
    let task = tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("serve Discord mock");
    });
    (format!("http://{address}"), state, task)
}

async fn discord_message(
    State(state): State<DiscordMock>,
    Json(payload): Json<Value>,
) -> axum::response::Response {
    state.payloads.lock().await.push(payload);
    let attempt = state.calls.fetch_add(1, Ordering::SeqCst);
    if attempt == 0 {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"message": "temporary failure"})),
        )
            .into_response()
    } else {
        (StatusCode::OK, Json(serde_json::json!({"id": "message-1"}))).into_response()
    }
}
