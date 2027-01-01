use auth::app::config::DatabaseConfig;
use auth::services::db::connect_db;
use auth::services::libertybans;
use sea_orm::{ConnectionTrait, DatabaseBackend, Statement};
use serial_test::serial;
use uuid::Uuid;

use super::support::{LiveApp, required_env};

const REPORTER: &str = "20000000-0000-4000-8000-000000000001";
const REPORTED: &str = "20000000-0000-4000-8000-000000000002";
const EMPTY: &str = "20000000-0000-4000-8000-000000000003";

#[tokio::test]
#[ignore = "requires isolated loopback PostgreSQL history and site databases"]
#[serial]
async fn real_history_is_read_only_empty_and_independent() {
    let history_url = required_env("SVO_STAGE6_HISTORY_DATABASE_URL");
    assert_loopback(&history_url);
    let admin_history_url = required_env("SVO_STAGE6_HISTORY_ADMIN_URL");
    assert_loopback(&admin_history_url);
    let provider = libertybans::from_url(history_url.clone());
    let app = LiveApp::spawn(Some(provider)).await;

    let read_only = connect_db(&DatabaseConfig {
        db_url: history_url,
    })
    .await
    .expect("connect read-only history role");
    let write = read_only
        .execute(Statement::from_string(
            DatabaseBackend::Postgres,
            "CREATE TABLE public.stage6_must_not_write (id integer)".to_string(),
        ))
        .await;
    assert!(write.is_err(), "lb_history must not write source databases");
    drop(read_only);

    let admin = app.issue_user_token("Stage6HistoryAdmin", true).await;
    let reporter = app
        .issue_user_token_with_id("Stage6HistoryReporter", REPORTER, None, false)
        .await;
    let _reported = app
        .issue_user_token_with_id("Stage6HistoryReported", REPORTED, None, false)
        .await;
    let _empty = app
        .issue_user_token_with_id("Stage6HistoryEmpty", EMPTY, None, false)
        .await;
    assert!(!reporter.access_token.is_empty());
    let suffix = Uuid::new_v4().simple().to_string()[..8].to_string();
    let owner = app
        .create_service_token(&admin, &format!("stage6-history-{suffix}"))
        .await;
    let restriction = app
        .post_json(
            &format!("/api/admin/users/{REPORTER}/restrictions/upload_skin"),
            &admin.access_token,
            serde_json::json!({"reason": "stage6 synthetic site restriction"}),
        )
        .await;
    assert!(restriction.status().is_success());

    let previous_id = Uuid::new_v4();
    let previous = app
        .post_json(
            "/api/reports",
            &owner,
            report_body(
                previous_id,
                REPORTER,
                REPORTED,
                "2027-01-01T11:59:59.123456Z",
            ),
        )
        .await;
    assert!(previous.status().is_success());
    let current_id = Uuid::new_v4();
    let current = app
        .post_json(
            "/api/reports",
            &owner,
            report_body(
                current_id,
                REPORTER,
                REPORTED,
                "2027-01-01T12:00:00.123456Z",
            ),
        )
        .await;
    assert!(current.status().is_success());

    let history = get_history(&app, &admin.access_token, current_id).await;
    for role in ["reporter", "reported"] {
        assert_eq!(history[role]["reports"]["status"], "ok");
        assert_eq!(history[role]["site"]["status"], "ok");
        assert_eq!(history[role]["libertybans"]["status"], "ok");
        assert_eq!(
            history[role]["reports"]["items"].as_array().unwrap().len(),
            1
        );
        assert_eq!(
            history[role]["reports"]["items"][0]["id"],
            previous_id.to_string()
        );
    }
    assert_eq!(history["reporter"]["player"]["siteAccountId"], REPORTER);
    assert!(history["reporter"]["player"]["avatarUrl"].is_null());
    assert_eq!(history["reported"]["player"]["siteAccountId"], REPORTED);
    assert_eq!(
        history["reporter"]["site"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        history["reported"]["site"]["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let reporter_lb = history["reporter"]["libertybans"]["items"]
        .as_array()
        .unwrap();
    assert_eq!(reporter_lb.len(), 2);
    assert!(reporter_lb.iter().any(|item| {
        item["punishmentType"] == "BAN" && item["state"] == "active" && item["expiresAt"].is_null()
    }));
    assert!(
        reporter_lb
            .iter()
            .any(|item| { item["punishmentType"] == "MUTE" && item["state"] == "expired" })
    );
    let reported_lb = history["reported"]["libertybans"]["items"]
        .as_array()
        .unwrap();
    assert_eq!(reported_lb.len(), 2);
    assert!(
        reported_lb
            .iter()
            .any(|item| { item["punishmentType"] == "WARN" && item["state"] == "revoked" })
    );
    assert!(
        reported_lb
            .iter()
            .any(|item| { item["punishmentType"] == "KICK" && item["state"] == "completed" })
    );
    assert!(reporter_lb.iter().chain(reported_lb).all(|item| {
        item["reason"]
            .as_str()
            .is_none_or(|reason| !reason.contains("IP-only"))
    }));

    let empty_id = Uuid::new_v4();
    let empty = app
        .post_json(
            "/api/reports",
            &owner,
            report_body(empty_id, EMPTY, REPORTED, "2027-01-01T12:01:00.123456Z"),
        )
        .await;
    assert!(empty.status().is_success());
    let empty_history = get_history(&app, &admin.access_token, empty_id).await;
    assert_eq!(empty_history["reporter"]["libertybans"]["status"], "ok");
    assert_eq!(
        empty_history["reporter"]["libertybans"]["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(empty_history["reporter"]["site"]["status"], "ok");
    assert_eq!(
        empty_history["reporter"]["site"]["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    let admin_history = connect_db(&DatabaseConfig {
        db_url: admin_history_url,
    })
    .await
    .expect("connect history administrator");
    admin_history
        .execute(Statement::from_string(
            DatabaseBackend::Postgres,
            "REVOKE SELECT ON reporting.player_history FROM lb_history".to_string(),
        ))
        .await
        .expect("revoke isolated history privilege");
    let unavailable = get_history(&app, &admin.access_token, current_id).await;
    for role in ["reporter", "reported"] {
        assert_eq!(unavailable[role]["libertybans"]["status"], "unavailable");
        assert_eq!(
            unavailable[role]["libertybans"]["items"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        assert_eq!(unavailable[role]["reports"]["status"], "ok");
        assert_eq!(unavailable[role]["site"]["status"], "ok");
    }
    assert_eq!(
        unavailable["reporter"]["site"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

fn assert_loopback(url: &str) {
    assert!(
        url.starts_with("postgres://") || url.starts_with("postgresql://"),
        "history DSN must be PostgreSQL"
    );
    assert!(
        url.contains("@127.0.0.1:") || url.contains("@localhost:"),
        "refusing non-loopback history DSN"
    );
}

fn report_body(
    report_id: Uuid,
    reporter: &str,
    reported: &str,
    submitted_at: &str,
) -> serde_json::Value {
    serde_json::json!({
        "reportId": report_id,
        "matchId": Uuid::new_v4(),
        "reporter": {"uuid": reporter, "name": "Stage6HistoryReporter", "team": "red"},
        "reported": {"uuid": reported, "name": "Stage6HistoryReported", "team": "blue"},
        "map": "stage6-history",
        "mode": "duel",
        "reason": "stage6 synthetic history",
        "submittedAt": submitted_at,
        "recordTick": 1,
    })
}

async fn get_history(app: &LiveApp, token: &str, report_id: Uuid) -> serde_json::Value {
    let response = app
        .get(&format!("/api/admin/reports/{report_id}/history"), token)
        .await;
    assert!(
        response.status().is_success(),
        "history failed: {}",
        response.text().await.unwrap_or_default()
    );
    response.json().await.expect("history JSON")
}
