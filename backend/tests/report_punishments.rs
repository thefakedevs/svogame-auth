mod common;

use common::TestApp;
use serde_json::{Value, json};
use uuid::Uuid;

#[tokio::test]
async fn only_the_owning_proxy_can_claim_once_and_confirm_a_real_punishment() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ReportAdmin", true, &[]).await;
    let user = app.issue_user_token("ReportUser", false, &[]).await;
    let service = app.create_service_token(&admin, "report-proxy").await;
    let other = app.create_service_token(&admin, "other-service").await;
    let token = &admin.access_token;
    let id = Uuid::new_v4();
    let player = Uuid::new_v4();
    let report = json!({
        "reportId": id, "matchId": Uuid::new_v4(),
        "reporter":{"uuid":Uuid::new_v4(),"name":"ReporterSyn","team":"red"},
        "reported":{"uuid":player,"name":"ReportedSyn","team":"blue"},
        "map":"Arena", "mode":"CTF", "reason":"test", "submittedAt":chrono::Utc::now()
    });
    assert!(
        app.post_json("/api/reports", &service, report)
            .await
            .status()
            .is_success()
    );
    let path = format!("/api/admin/reports/{id}/punishment");
    let decision = format!("/api/admin/reports/{id}/decision");
    let claim = "/api/reports/punishments/claim";
    let action = json!({"role":"REPORTED","action":"warn","duration":"1d","reason":"Проверка","playerUuid":Uuid::new_v4()});
    assert_eq!(
        app.post_json(&path, &user.access_token, action.clone())
            .await
            .status(),
        403
    );
    assert_eq!(
        app.post_json(&path, token, action.clone()).await.status(),
        200
    );
    assert_eq!(
        app.post_json(&path, token, action.clone()).await.status(),
        409
    );
    assert_eq!(
        app.post_json(&decision, token, json!({"status":"REVIEWED"}))
            .await
            .status(),
        409
    );
    assert_eq!(app.post_json(claim, &other, json!({})).await.status(), 204);
    assert_eq!(app.post_json(claim, token, json!({})).await.status(), 403);
    let job: Value = app
        .post_json(claim, &service, json!({}))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(job["playerUuid"], player.to_string());
    assert_eq!(job["reason"], "Проверка");
    assert_eq!(
        app.post_json(claim, &service, json!({})).await.status(),
        204
    );
    let ack = format!(
        "/api/reports/punishments/{}/result",
        job["id"].as_str().unwrap()
    );
    let result = json!({"status":"APPLIED","punishmentId":"123"});
    assert_eq!(
        app.put_json(&ack, &other, result.clone()).await.status(),
        404
    );
    assert_eq!(
        app.put_json(&ack, &service, json!({"status":"APPLIED"}))
            .await
            .status(),
        400
    );
    for _ in 0..2 {
        assert_eq!(
            app.put_json(&ack, &service, result.clone()).await.status(),
            200
        );
    }
    assert_eq!(
        app.put_json(&ack, &service, json!({"status":"REJECTED"}))
            .await
            .status(),
        409
    );
    let history: Value = app.get_json(&path, token).await.json().await.unwrap();
    assert_eq!(history[0]["punishmentId"], "123");
    assert_eq!(history[0]["status"], "APPLIED");
    assert_eq!(app.post_json(&path, token, action).await.status(), 409);
    assert_eq!(
        app.post_json(&decision, token, json!({"status":"REVIEWED"}))
            .await
            .status(),
        200
    );
}

use auth::services::libertybans::{
    LibertyBansError, LibertyBansHistoryProvider, LibertyBansPunishment,
};

struct PersonalHistory;

#[async_trait::async_trait]
impl LibertyBansHistoryProvider for PersonalHistory {
    async fn history(
        &self,
        player_uuid: Uuid,
    ) -> Result<Vec<LibertyBansPunishment>, LibertyBansError> {
        Ok(vec![LibertyBansPunishment {
            id: "123".into(),
            punishment_type: "MUTE".into(),
            state: "active".into(),
            reason: Some(player_uuid.to_string()),
            created_at: None,
            expires_at: None,
            revoked_at: None,
        }])
    }
}

#[tokio::test]
async fn a_profile_is_private_and_admin_can_punish_without_a_report() {
    let app = TestApp::spawn_with_libertybans_provider(std::sync::Arc::new(PersonalHistory)).await;
    let admin = app.issue_user_token("ProfileAdmin", true, &[]).await;
    let user = app.issue_user_token("ProfileUser", false, &[]).await;
    let proxy = app.create_service_token(&admin, "report-proxy").await;
    let path = format!("/api/admin/users/{}/libertybans", user.user_id);
    let me = format!("/api/user/me/libertybans?userId={}", admin.user_id);
    let personal: Value = app
        .get_json(&me, &user.access_token)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(personal["items"][0]["reason"], user.user_id);
    assert_eq!(app.get_json(&me, &proxy).await.status(), 403);
    assert_eq!(app.get_json(&path, &user.access_token).await.status(), 403);
    let review: Value = app
        .get_json(&path, &admin.access_token)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(review["items"], personal["items"]);
    let action =
        json!({"action":"mute","duration":"1h","reason":"Проверка","playerUuid":admin.user_id});
    assert_eq!(
        app.post_json(&path, &user.access_token, action.clone())
            .await
            .status(),
        403
    );
    assert_eq!(
        app.post_json(&path, &admin.access_token, action.clone())
            .await
            .status(),
        200
    );
    assert_eq!(
        app.post_json(&path, &admin.access_token, action)
            .await
            .status(),
        409
    );
    let queued: Value = app
        .post_json("/api/reports/punishments/claim", &proxy, json!({}))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(queued["playerUuid"], user.user_id);
    assert!(queued["reportId"].is_null());
    let ack = format!(
        "/api/reports/punishments/{}/result",
        queued["id"].as_str().unwrap()
    );
    assert_eq!(
        app.put_json(
            &ack,
            &proxy,
            json!({"status":"APPLIED","punishmentId":"123"})
        )
        .await
        .status(),
        200
    );
    let jobs: Value = app
        .get_json(&format!("{path}/jobs"), &admin.access_token)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(jobs[0]["status"], "APPLIED");
    assert_eq!(jobs[0]["punishmentId"], "123");
}
