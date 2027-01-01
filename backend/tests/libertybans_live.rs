//! Opt-in. The report and accounts exist only in the test SQLite database.
mod common;

use auth::services::libertybans;
use common::TestApp;
use serde_json::{Value, json};
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires a read-only LibertyBans DSN and two UUIDs with expected row counts"]
async fn reads_both_histories_through_superuser_api() {
    let source = libertybans::from_env();
    let app = TestApp::spawn_with_libertybans_provider(source.clone()).await;
    let admin = app.issue_user_token("HistoryTestAdmin", true, &[]).await;
    let token = app.create_service_token(&admin, "history-test").await;
    let report_id = Uuid::new_v4();
    let participant = |key| Uuid::parse_str(&std::env::var(key).unwrap()).unwrap();
    let author = participant("LB_TEST_REPORTER");
    let target = participant("LB_TEST_REPORTED");
    let response = app
        .post_json(
            "/api/reports",
            &token,
            json!({
                "reportId": report_id, "matchId": Uuid::new_v4(),
                "reporter": {"uuid":author, "name":"TestAuthor", "team":"red"},
                "reported": {"uuid":target, "name":"TestTarget", "team":"blue"},
                "map":"test", "mode":"duel", "reason":"history integration",
                "submittedAt":"2027-01-01T12:00:00Z", "recordTick":null
            }),
        )
        .await;
    assert!(response.status().is_success());
    let history: Value = app
        .get_json(
            &format!("/api/admin/reports/{report_id}/history"),
            &admin.access_token,
        )
        .await
        .json()
        .await
        .unwrap();
    for (role, key, player) in [
        ("reporter", "LB_TEST_REPORTER_COUNT", author),
        ("reported", "LB_TEST_REPORTED_COUNT", target),
    ] {
        let section = &history[role]["libertybans"];
        assert_eq!(section["status"], "ok");
        let items = section["items"].as_array().unwrap();
        assert_eq!(
            items.len(),
            std::env::var(key).unwrap().parse::<usize>().unwrap()
        );
        let direct = source.history(player).await.unwrap();
        assert_eq!(items.len(), direct.len());
        for (item, expected) in items.iter().zip(direct) {
            assert!(
                item["id"] == expected.id && item["punishmentType"] == expected.punishment_type
            );
            assert!(item["state"] == expected.state && item["reason"] == json!(expected.reason));
            assert!(item["revokedAt"].is_null() && item["createdAt"].is_string());
        }
    }
    assert!(source.history(Uuid::new_v4()).await.unwrap().is_empty());
}
