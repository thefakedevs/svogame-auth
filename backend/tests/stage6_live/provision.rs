use auth::services::libertybans;
use serial_test::serial;

use super::support::{LiveApp, required_env};

const ADMIN_ID: &str = "30000000-0000-4000-8000-000000000010";
const ORDINARY_ID: &str = "30000000-0000-4000-8000-000000000011";
const REPORTER_ID: &str = "30000000-0000-4000-8000-000000000001";
const REPORTED_ID: &str = "30000000-0000-4000-8000-000000000002";

#[tokio::test]
#[ignore = "provisions isolated stage-6 identities into a protected file"]
#[serial]
async fn provision_shared_credentials() {
    let output = required_env("SVO_STAGE6_CREDENTIALS_OUT");
    let path = std::path::PathBuf::from(&output);
    assert!(
        path.is_absolute(),
        "credentials output must be an absolute path"
    );
    assert!(
        !path.exists(),
        "refusing to overwrite existing credentials file"
    );
    let history_url = required_env("SVO_STAGE6_HISTORY_DATABASE_URL");
    let app = LiveApp::spawn(Some(libertybans::from_url(history_url))).await;
    let admin = app
        .issue_user_token_with_id("Stage6SharedAdmin", ADMIN_ID, None, true)
        .await;
    let ordinary = app
        .issue_user_token_with_id("Stage6SharedUser", ORDINARY_ID, None, false)
        .await;
    let reporter = app
        .issue_user_token_with_id("Stage6GameReporter", REPORTER_ID, None, false)
        .await;
    let reported = app
        .issue_user_token_with_id("Stage6GameReported", REPORTED_ID, None, false)
        .await;
    let owner_name = required_env("SVO_STAGE6_OWNER_NAME");
    let owner = app.create_service_token(&admin, &owner_name).await;
    let (uploader_id, scoped) = app.create_uploader(&admin, &owner_name).await;
    let reporter_check = create_lm_check(&app, &owner, REPORTER_ID).await;
    let reported_check = create_lm_check(&app, &owner, REPORTED_ID).await;

    let credentials = serde_json::json!({
        "backendBaseUrl": app.address.clone(),
        "ownerSystemName": owner_name,
        "ownerServiceToken": owner,
        "archiveUploaderId": uploader_id,
        "gameScopedToken": scoped,
        "admin": {"userId": admin.user_id, "accessToken": admin.access_token},
        "ordinaryUser": {"userId": ordinary.user_id, "accessToken": ordinary.access_token},
        "reporter": {"userId": reporter.user_id, "accessToken": reporter.access_token},
        "reported": {"userId": reported.user_id, "accessToken": reported.access_token},
        "littlemice": {
            "reporterCheckId": reporter_check,
            "reportedCheckId": reported_check
        }
    });
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&credentials).expect("credentials JSON"),
    )
    .expect("write protected stage-6 credentials");
    println!("stage-6 credentials written to {}", path.display());
}

#[tokio::test]
#[ignore = "starts a persistent isolated stage-6 stand until Ctrl+C"]
#[serial]
async fn serve_shared_stand() {
    let history_url = required_env("SVO_STAGE6_HISTORY_DATABASE_URL");
    let app = LiveApp::spawn(Some(libertybans::from_url(history_url))).await;
    println!("STAGE6_STAND_URL={}", app.address);
    if let Ok(output) = std::env::var("SVO_STAGE6_ADDRESS_OUT") {
        std::fs::write(&output, format!("{}\n", app.address))
            .expect("write non-secret stage-6 address");
    }
    tokio::signal::ctrl_c()
        .await
        .expect("wait for stage-6 stand shutdown");
}

async fn create_lm_check(app: &LiveApp, owner: &str, player_uuid: &str) -> String {
    let response = app
        .post_json(
            "/api/littlemice/checks",
            owner,
            serde_json::json!({"playerUuid": player_uuid}),
        )
        .await;
    assert!(
        response.status().is_success(),
        "create independent LM check: {}",
        response.text().await.unwrap_or_default()
    );
    response
        .json::<serde_json::Value>()
        .await
        .expect("LM check JSON")["id"]
        .as_str()
        .expect("LM check ID")
        .to_string()
}
