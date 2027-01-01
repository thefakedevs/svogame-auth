use serial_test::serial;
use uuid::Uuid;

use super::support::{BROWSER_PROOF_PNG_FILES, LiveApp, load_browser_png};

const REPORTER: &str = "40000000-0000-4000-8000-000000000001";
const REPORTED: &str = "40000000-0000-4000-8000-000000000002";

#[tokio::test]
#[ignore = "requires isolated loopback PostgreSQL, RustFS and browser PNG fixtures"]
#[serial]
async fn separate_report_has_two_independent_readable_lm_checks() {
    let app = LiveApp::spawn(None).await;
    let admin = app.issue_user_token("Stage6BrowserProofAdmin", true).await;
    let ordinary = app.issue_user_token("Stage6BrowserProofUser", false).await;
    let suffix = Uuid::new_v4().simple().to_string()[..8].to_string();
    let owner = app
        .create_service_token(&admin, &format!("stage6-browser-proof-{suffix}"))
        .await;
    let report_id = Uuid::parse_str("00000100-6000-4000-8000-1a2b3c4d5e6f").unwrap();
    let created = app
        .post_json(
            "/api/reports",
            &owner,
            serde_json::json!({
                "reportId": report_id,
                "matchId": Uuid::new_v4(),
                "reporter": {"uuid": REPORTER, "name": "BrowserProofReporter", "team": "red"},
                "reported": {"uuid": REPORTED, "name": "BrowserProofReported", "team": "blue"},
                "map": "stage6-browser-proof",
                "mode": "duel",
                "reason": "two independent readable LM checks",
                "submittedAt": "2027-01-01T12:00:00.123456Z",
                "recordTick": 1,
            }),
        )
        .await;
    assert!(created.status().is_success());

    let mut uploaded = Vec::new();
    for (role, player, (file_name, crop)) in [
        ("reporter", REPORTER, BROWSER_PROOF_PNG_FILES[0]),
        ("reported", REPORTED, BROWSER_PROOF_PNG_FILES[1]),
    ] {
        let check = app
            .post_json(
                "/api/littlemice/checks",
                &owner,
                serde_json::json!({"playerUuid": player}),
            )
            .await;
        assert!(check.status().is_success());
        let check: serde_json::Value = check.json().await.unwrap();
        let check_id = check["id"].as_str().unwrap().to_string();
        let push_url = check["pushUrl"].as_str().unwrap().to_string();
        let delivery = app
            .put_json(
                &format!("/api/reports/{report_id}/checks/{role}/delivery"),
                &owner,
                serde_json::json!({"status":"ACCEPTED","checkId":check_id,"failureReason":null}),
            )
            .await;
        assert!(delivery.status().is_success());

        let png = load_browser_png(file_name, crop);
        let part = reqwest::multipart::Part::bytes(png.clone())
            .file_name(file_name.to_string())
            .mime_str("image/png")
            .expect("PNG MIME");
        let form = reqwest::multipart::Form::new().part("screenshot", part);
        let pushed = app
            .client
            .post(&push_url)
            .multipart(form)
            .send()
            .await
            .expect("standard LM push flow");
        assert!(
            pushed.status().is_success(),
            "push {check_id}: {}",
            pushed.text().await.unwrap_or_default()
        );
        let ack: serde_json::Value = pushed.json().await.unwrap();
        assert_eq!(ack["status"], "ok");
        assert_eq!(ack["checkId"], check_id);
        uploaded.push((role, check_id, png));
    }

    assert_ne!(uploaded[0].1, uploaded[1].1);
    let detail = app
        .get(
            &format!("/api/admin/reports/{report_id}"),
            &admin.access_token,
        )
        .await;
    assert!(detail.status().is_success());
    let detail: serde_json::Value = detail.json().await.unwrap();
    for (role, check_id, expected) in &uploaded {
        let check = detail["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|check| check["role"] == *role)
            .expect("report role check");
        assert_eq!(check["checkId"], *check_id);
        assert_eq!(check["materialsStatus"], "READY");
        assert_eq!(check["littlemiceStatus"], "passed");
        let path = check["screenshotUrl"].as_str().expect("screenshot URL");
        let response = app.get(path, &admin.access_token).await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("image/png")
        );
        let bytes = response.bytes().await.expect("proof PNG bytes");
        assert_eq!(bytes.as_ref(), expected.as_slice());
        image::load_from_memory(&bytes).expect("proof PNG must decode");
        let forbidden = app.get(path, &ordinary.access_token).await;
        assert_eq!(forbidden.status(), reqwest::StatusCode::FORBIDDEN);
    }

    println!("BROWSER_PROOF_REPORT_ID={report_id}");
    println!(
        "BROWSER_PROOF_CHECK_IDS={},{}",
        uploaded[0].1, uploaded[1].1
    );
}
