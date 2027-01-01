use super::*;

#[tokio::test]
#[serial]
async fn list_compact_checks_match_detail_and_accounts() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("DirectoryAdmin", true, &[]).await;
    let user = app.issue_user_token("DirectoryUser", false, &[]).await;
    let service = app.create_service_token(&admin, "directory-service").await;

    let empty = app
        .get_json("/api/admin/reports", &admin.access_token)
        .await
        .json::<serde_json::Value>()
        .await
        .expect("empty list");
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["items"].as_array().expect("items").len(), 0);

    app.issue_user_token_with_id(
        "ReporterSyn",
        REPORTER,
        Some("https://avatars.test/reporter.png"),
    )
    .await;
    app.issue_user_token_with_id(
        "ReportedSyn",
        REPORTED,
        Some("https://avatars.test/reported.png"),
    )
    .await;
    create_report(&app, &service).await;
    let second_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    create_report_with_id(&app, &service, second_id, Some(10020)).await;

    let reporter_check = create_littlemice_check(&app, &service, REPORTER).await;
    let reporter_check_id = reporter_check["id"].as_str().expect("check ID");
    let accepted = app
        .put_json(
            &format!("/api/reports/{REPORT_ID}/checks/reporter/delivery"),
            &service,
            serde_json::json!({
                "status": "ACCEPTED",
                "checkId": reporter_check_id
            }),
        )
        .await;
    assert!(accepted.status().is_success());
    let busy = app
        .put_json(
            &format!("/api/reports/{REPORT_ID}/checks/reported/delivery"),
            &service,
            serde_json::json!({"status": "BUSY", "checkId": null}),
        )
        .await;
    assert!(busy.status().is_success());

    let model = LittlemiceCheck::find_by_id(Uuid::parse_str(reporter_check_id).expect("UUID"))
        .one(&app.db)
        .await
        .expect("load check")
        .expect("check exists");
    let mut active: LittlemiceCheckActiveModel = model.into();
    active.status = Set("passed".to_string());
    active.screenshot_s3_key = Set(None);
    active
        .update(&app.db)
        .await
        .expect("mark passed without file");

    let guest = app.get_without_auth("/api/admin/reports").await;
    assert_eq!(guest.status(), reqwest::StatusCode::UNAUTHORIZED);
    let ordinary = app.get_json("/api/admin/reports", &user.access_token).await;
    assert_eq!(ordinary.status(), reqwest::StatusCode::FORBIDDEN);
    let service_denied = app.get_json("/api/admin/reports", &service).await;
    assert_eq!(service_denied.status(), reqwest::StatusCode::FORBIDDEN);

    let list = app
        .get_json("/api/admin/reports?perPage=20", &admin.access_token)
        .await;
    assert!(list.status().is_success());
    let list: serde_json::Value = list.json().await.expect("list JSON");
    assert_eq!(list["total"], 2);
    assert_eq!(list["items"].as_array().expect("items").len(), 2);
    let item = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == REPORT_ID)
        .expect("current report");
    assert_eq!(item["reporter"]["siteAccountId"], REPORTER);
    assert_eq!(
        item["reporter"]["avatarUrl"],
        "https://avatars.test/reporter.png"
    );
    assert_eq!(item["reported"]["siteAccountId"], REPORTED);
    let checks = item["checks"].as_array().expect("compact checks");
    assert_eq!(checks.len(), 2);
    for check in checks {
        assert!(check.get("checkId").is_none());
        assert!(check.get("materialsError").is_none());
        assert!(check.get("screenshotUrl").is_none());
        assert!(check.get("failureReason").is_none());
    }
    let reporter = checks
        .iter()
        .find(|check| check["role"] == "reporter")
        .expect("reporter");
    let reported = checks
        .iter()
        .find(|check| check["role"] == "reported")
        .expect("reported");
    assert_eq!(reporter["deliveryStatus"], "ACCEPTED");
    assert_eq!(reporter["materialsStatus"], "UNAVAILABLE");
    assert_eq!(reporter["littlemiceStatus"], "passed");
    assert_eq!(reported["deliveryStatus"], "BUSY");
    assert_eq!(reported["materialsStatus"], "UNAVAILABLE");
    assert!(reported["littlemiceStatus"].is_null());

    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("detail JSON");
    let detail_reporter = detail["checks"]
        .as_array()
        .expect("detail checks")
        .iter()
        .find(|check| check["role"] == "reporter")
        .expect("detail reporter");
    assert_eq!(
        detail_reporter["deliveryStatus"],
        reporter["deliveryStatus"]
    );
    assert_eq!(
        detail_reporter["materialsStatus"],
        reporter["materialsStatus"]
    );
    assert_eq!(
        detail_reporter["littlemiceStatus"],
        reporter["littlemiceStatus"]
    );
    assert!(detail_reporter["screenshotUrl"].is_null());
    assert_eq!(detail["reporter"]["siteAccountId"], REPORTER);
    assert_eq!(
        detail["reporter"]["avatarUrl"],
        "https://avatars.test/reporter.png"
    );

    PlayerReportCheck::delete_many()
        .filter(PlayerReportCheckColumn::ReportId.eq(Uuid::parse_str(REPORT_ID).unwrap()))
        .filter(PlayerReportCheckColumn::PlayerRole.eq("reported"))
        .exec(&app.db)
        .await
        .expect("delete synthetic reported check");
    let list = app
        .get_json("/api/admin/reports?perPage=20", &admin.access_token)
        .await
        .json::<serde_json::Value>()
        .await
        .expect("list with missing check");
    let item = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == REPORT_ID)
        .expect("current report");
    let reported = item["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .find(|check| check["role"] == "reported")
        .expect("reported");
    assert_eq!(reported["deliveryStatus"], "UNAVAILABLE");
    assert_eq!(reported["materialsStatus"], "UNAVAILABLE");
    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await;
    assert!(detail.status().is_success());
    let detail: serde_json::Value = detail.json().await.expect("detail with missing check");
    let reported = detail["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .find(|check| check["role"] == "reported")
        .expect("reported");
    assert_eq!(reported["deliveryStatus"], "UNAVAILABLE");
    assert_eq!(reported["materialsStatus"], "UNAVAILABLE");
}

#[tokio::test]
#[serial]
async fn site_history_requires_confirmed_account() {
    let app = TestApp::spawn().await;
    let admin = app
        .issue_user_token("AccountConfirmedAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "account-confirmed-service")
        .await;
    app.issue_user_token_with_id(
        "ReporterSyn",
        REPORTER,
        Some("https://avatars.test/reporter.png"),
    )
    .await;
    app.issue_user_token_with_id("ReportedSyn", REPORTED, None)
        .await;
    create_report(&app, &service).await;
    let history = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/history"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("confirmed history");
    for role in ["reporter", "reported"] {
        assert_eq!(history[role]["site"]["status"], "ok");
        assert_eq!(history[role]["site"]["items"].as_array().unwrap().len(), 0);
        assert_eq!(history[role]["reports"]["status"], "ok");
        assert_eq!(history[role]["libertybans"]["status"], "unconfigured");
    }
    assert_eq!(history["reporter"]["player"]["siteAccountId"], REPORTER);
    assert_eq!(
        history["reporter"]["player"]["avatarUrl"],
        "https://avatars.test/reporter.png"
    );
    assert_eq!(history["reported"]["player"]["siteAccountId"], REPORTED);
    assert!(history["reported"]["player"]["avatarUrl"].is_null());
    drop(app);

    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("AccountMissingAdmin", true, &[]).await;
    let service = app
        .create_service_token(&admin, "account-missing-service")
        .await;
    app.issue_user_token_with_id(
        "ReporterSyn",
        OTHER_PLAYER,
        Some("https://avatars.test/wrong-account.png"),
    )
    .await;
    create_report(&app, &service).await;
    let history = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/history"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("missing account history");
    for role in ["reporter", "reported"] {
        assert_eq!(history[role]["site"]["status"], "unavailable");
        assert_eq!(history[role]["site"]["items"].as_array().unwrap().len(), 0);
        assert_eq!(history[role]["reports"]["status"], "ok");
        assert!(history[role]["player"]["siteAccountId"].is_null());
        assert!(history[role]["player"]["avatarUrl"].is_null());
    }
    drop(app);

    let app =
        TestApp::spawn_with_site_account_resolver(Arc::new(UnconfiguredSiteAccountResolver)).await;
    let admin = app
        .issue_user_token("AccountUnconfiguredAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "account-unconfigured-service")
        .await;
    app.issue_user_token_with_id("ReporterSyn", REPORTER, None)
        .await;
    app.issue_user_token_with_id("ReportedSyn", REPORTED, None)
        .await;
    create_report(&app, &service).await;
    let history = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/history"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("unconfigured account history");
    for role in ["reporter", "reported"] {
        assert_eq!(history[role]["site"]["status"], "unconfigured");
        assert_eq!(history[role]["reports"]["status"], "ok");
        assert!(history[role]["player"]["siteAccountId"].is_null());
    }
    drop(app);

    let app = TestApp::spawn_with_site_account_resolver(Arc::new(FailingSiteAccountResolver)).await;
    let admin = app.issue_user_token("AccountFailureAdmin", true, &[]).await;
    let service = app
        .create_service_token(&admin, "account-failure-service")
        .await;
    create_report(&app, &service).await;
    let history = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/history"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("failing account history");
    for role in ["reporter", "reported"] {
        assert_eq!(history[role]["site"]["status"], "unavailable");
        assert_eq!(history[role]["reports"]["status"], "ok");
        assert!(history[role]["player"]["siteAccountId"].is_null());
    }
}
