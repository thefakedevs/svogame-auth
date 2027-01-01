use super::*;
use auth::services::report_archives::ARCHIVE_MAX_BYTES;
use aws_sdk_s3::error::ProvideErrorMetadata;
use common::test_s3_client;
use tokio::sync::Barrier;

async fn send_zip_owned(
    client: reqwest::Client,
    url: String,
    token: String,
    match_id: String,
    recording_id: String,
    record_tick: i64,
    bytes: Vec<u8>,
    sha256: String,
) -> reqwest::StatusCode {
    client
        .put(url)
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, "application/zip")
        .header("X-Match-Id", match_id)
        .header("X-Recording-Id", recording_id)
        .header("X-Record-Tick", record_tick.to_string())
        .header("X-Archive-Sha256", sha256)
        .body(bytes)
        .send()
        .await
        .expect("concurrent ZIP upload")
        .status()
}

fn spawn_upload(
    app: &TestApp,
    token: &str,
    report_id: &str,
    recording_id: &str,
    bytes: Vec<u8>,
    barrier: Arc<Barrier>,
    label: &'static str,
) -> tokio::task::JoinHandle<(&'static str, reqwest::StatusCode)> {
    let client = app.client.clone();
    let url = app.url(&format!("/api/reports/{report_id}/archive/content"));
    let token = token.to_string();
    let match_id = MATCH_ID.to_string();
    let recording_id = recording_id.to_string();
    let sha256 = sha256_hex(&bytes);
    tokio::spawn(async move {
        barrier.wait().await;
        let status = send_zip_owned(
            client,
            url,
            token,
            match_id,
            recording_id,
            10020,
            bytes,
            sha256,
        )
        .await;
        (label, status)
    })
}

async fn create_archive_uploader(
    app: &TestApp,
    admin: &common::IssuedUser,
    owner_system_name: &str,
) -> (String, String) {
    let response = app
        .post_json(
            "/api/admin/report-archive-uploaders",
            &admin.access_token,
            serde_json::json!({
                "ownerSystemName": owner_system_name,
                "description": "synthetic game uploader"
            }),
        )
        .await;
    assert!(
        response.status().is_success(),
        "{}",
        response.text().await.unwrap_or_default()
    );
    let body: serde_json::Value = response.json().await.expect("uploader JSON");
    (
        body["id"].as_str().expect("uploader ID").to_string(),
        body["plaintextToken"]
            .as_str()
            .expect("uploader plaintext")
            .to_string(),
    )
}

async fn rotate_archive_uploader(
    app: &TestApp,
    admin: &common::IssuedUser,
    uploader_id: &str,
) -> (String, String) {
    let response = app
        .post_json(
            &format!("/api/admin/report-archive-uploaders/{uploader_id}/rotate"),
            &admin.access_token,
            serde_json::json!({"reason": "synthetic rotation"}),
        )
        .await;
    assert!(response.status().is_success());
    let body: serde_json::Value = response.json().await.expect("rotated uploader JSON");
    (
        body["id"].as_str().expect("rotated ID").to_string(),
        body["plaintextToken"]
            .as_str()
            .expect("rotated plaintext")
            .to_string(),
    )
}

#[tokio::test]
#[serial]
async fn sdk_raw_status_and_checksum_mode_are_compatible_with_mock() {
    let checksum_expected = std::env::var("AWS_REQUEST_CHECKSUM_CALCULATION")
        .map(|mode| !mode.eq_ignore_ascii_case("WHEN_REQUIRED"))
        .unwrap_or(true);
    let app = TestApp::spawn().await;
    let endpoint = app.config.s3.endpoint.as_deref().expect("s3 endpoint");
    let client = test_s3_client(endpoint).await;
    let bucket = &app.config.s3.bucket;

    client
        .put_object()
        .bucket(bucket)
        .key("protocol/probe.zip")
        .body(aws_sdk_s3::primitives::ByteStream::from_static(
            b"protocol-body",
        ))
        .send()
        .await
        .expect("default-checksum PUT");
    let stats = app.s3_stats().await;
    assert_eq!(stats["checksumValidated"], checksum_expected);
    assert_eq!(stats["putAttempts"], 1);

    let error = client
        .put_object()
        .bucket(bucket)
        .key("protocol/probe.zip")
        .if_none_match("*")
        .body(aws_sdk_s3::primitives::ByteStream::from_static(
            b"protocol-body",
        ))
        .send()
        .await
        .expect_err("empty 412 response");
    let status = error
        .raw_response()
        .map(|response| response.status().as_u16());
    let code_present = error
        .as_service_error()
        .and_then(|service_error| service_error.code())
        .is_some();
    assert_eq!(status, Some(412));
    assert!(!code_present);
    assert_eq!(app.s3_stats().await["putAttempts"], 2);

    let missing = client
        .get_object()
        .bucket(bucket)
        .key("protocol/missing.zip")
        .send()
        .await
        .expect_err("empty 404 response");
    let status = missing
        .raw_response()
        .map(|response| response.status().as_u16());
    let code_present = missing
        .as_service_error()
        .and_then(|service_error| service_error.code())
        .is_some();
    assert_eq!(status, Some(404));
    assert!(code_present);
}

#[tokio::test]
#[serial]
async fn archive_happy_path_repeat_download_and_late_status() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ArchiveHappyAdmin", true, &[]).await;
    let user = app.issue_user_token("ArchiveHappyUser", false, &[]).await;
    let service = app
        .create_service_token(&admin, "archive-happy-service")
        .await;
    create_report(&app, &service).await;
    let download_path = format!("/api/admin/reports/{REPORT_ID}/archive");

    let not_ready = app.get_json(&download_path, &admin.access_token).await;
    assert_eq!(not_ready.status(), reqwest::StatusCode::CONFLICT);
    let guest = app.get_without_auth(&download_path).await;
    assert_eq!(guest.status(), reqwest::StatusCode::UNAUTHORIZED);
    let ordinary = app.get_json(&download_path, &user.access_token).await;
    assert_eq!(ordinary.status(), reqwest::StatusCode::FORBIDDEN);
    let service_denied = app.get_json(&download_path, &service).await;
    assert_eq!(service_denied.status(), reqwest::StatusCode::FORBIDDEN);

    for attempt in 0..2 {
        let uploaded = upload_stage1(&app, &service, REPORT_ID, RECORDING_ID).await;
        assert!(
            uploaded.status().is_success(),
            "{}",
            uploaded.text().await.unwrap_or_default()
        );
        let body: serde_json::Value = uploaded.json().await.expect("archive response");
        assert_eq!(body["status"], "READY");
        assert_eq!(body["ready"], true);
        assert!(body.get("storageKey").is_none());

        if attempt == 0 {
            // The first download must succeed independently of the repeated PUT below.
            let first_download = app.get_json(&download_path, &admin.access_token).await;
            assert!(first_download.status().is_success());
            let first_bytes = first_download.bytes().await.expect("first downloaded ZIP");
            assert_eq!(first_bytes.len(), STAGE1_ZIP.len());
            assert_eq!(sha256_hex(&first_bytes), sha256_hex(STAGE1_ZIP));
            assert_eq!(app.s3_stats().await["putAttempts"], 1);
        }
    }
    assert_eq!(app.s3_stats().await["putAttempts"], 1);

    let stored = report_model(&app, REPORT_ID).await;
    assert_eq!(
        stored.recording_id,
        Some(Uuid::parse_str(RECORDING_ID).unwrap())
    );
    assert_eq!(
        stored.archive_sha256.as_deref(),
        Some(sha256_hex(STAGE1_ZIP).as_str())
    );
    assert_eq!(stored.archive_size_bytes, Some(STAGE1_ZIP.len() as i64));
    assert!(stored.archive_confirmed_at.is_some());

    let downloaded = app.get_json(&download_path, &admin.access_token).await;
    assert!(downloaded.status().is_success());
    assert_eq!(
        downloaded
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/zip")
    );
    assert_eq!(
        downloaded
            .headers()
            .get(reqwest::header::CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok()),
        Some(format!("attachment; filename=\"report-{REPORT_ID}.zip\"").as_str())
    );
    assert_eq!(
        downloaded
            .headers()
            .get(reqwest::header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("private, no-store")
    );
    let bytes = downloaded.bytes().await.expect("downloaded ZIP");
    assert_eq!(bytes.as_ref(), STAGE1_ZIP);
    assert_eq!(sha256_hex(&bytes), sha256_hex(STAGE1_ZIP));

    for status in ["FAILED", "PROCESSING"] {
        let late = app
            .put_json(
                &format!("/api/reports/{REPORT_ID}/archive"),
                &service,
                serde_json::json!({"status": status, "storageKey": null}),
            )
            .await;
        assert_eq!(late.status(), reqwest::StatusCode::CONFLICT);
    }
    assert_eq!(report_model(&app, REPORT_ID).await.archive_status, "READY");

    let alternate = make_flashback_zip(&flashback_metadata(3600), b"alternate-chunk");
    let different = upload_zip(
        &app,
        &service,
        REPORT_ID,
        MATCH_ID,
        RECORDING_ID,
        10020,
        &alternate,
        &sha256_hex(&alternate),
    )
    .await;
    assert_eq!(different.status(), reqwest::StatusCode::CONFLICT);
    let different_recording = upload_stage1(&app, &service, REPORT_ID, ALT_RECORDING_ID).await;
    assert_eq!(different_recording.status(), reqwest::StatusCode::CONFLICT);
    assert_eq!(app.s3_keys().await.len(), 1);

    let stored = report_model(&app, REPORT_ID).await;
    app.delete_s3_object(stored.archive_s3_key.as_deref().unwrap())
        .await;
    let missing = app.get_json(&download_path, &admin.access_token).await;
    assert_eq!(missing.status(), reqwest::StatusCode::NOT_FOUND);
}

#[tokio::test]
#[serial]
async fn archive_repeat_verifies_object_and_restores_missing() {
    let app = TestApp::spawn().await;
    let admin = app
        .issue_user_token("ArchiveIntegrityAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "archive-integrity-service")
        .await;
    create_report(&app, &service).await;

    let first = upload_stage1(&app, &service, REPORT_ID, RECORDING_ID).await;
    assert!(first.status().is_success());
    assert_eq!(app.s3_stats().await["putAttempts"], 1);

    let stored = report_model(&app, REPORT_ID).await;
    let key = stored.archive_s3_key.expect("archive key");
    let endpoint = app.config.s3.endpoint.as_deref().expect("s3 endpoint");
    let client = test_s3_client(endpoint).await;
    let corrupted = vec![b'X'; STAGE1_ZIP.len()];
    client
        .put_object()
        .bucket(&app.config.s3.bucket)
        .key(&key)
        .body(aws_sdk_s3::primitives::ByteStream::from(corrupted.clone()))
        .send()
        .await
        .expect("inject corrupted object");
    assert_eq!(app.s3_stats().await["putAttempts"], 2);

    let mismatch = upload_stage1(&app, &service, REPORT_ID, RECORDING_ID).await;
    assert_eq!(mismatch.status(), reqwest::StatusCode::CONFLICT);
    assert_eq!(app.s3_stats().await["putAttempts"], 2);
    assert_eq!(report_model(&app, REPORT_ID).await.archive_status, "READY");
    let preserved = client
        .get_object()
        .bucket(&app.config.s3.bucket)
        .key(&key)
        .send()
        .await
        .expect("read preserved object")
        .body
        .collect()
        .await
        .expect("preserved object body")
        .into_bytes();
    assert_eq!(preserved.as_ref(), corrupted.as_slice());

    app.delete_s3_object(&key).await;
    let restored = upload_stage1(&app, &service, REPORT_ID, RECORDING_ID).await;
    assert!(
        restored.status().is_success(),
        "{}",
        restored.text().await.unwrap_or_default()
    );
    assert_eq!(app.s3_stats().await["putAttempts"], 3);
    let downloaded = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/archive"),
            &admin.access_token,
        )
        .await;
    assert!(downloaded.status().is_success());
    let bytes = downloaded.bytes().await.expect("restored ZIP");
    assert_eq!(bytes.len(), STAGE1_ZIP.len());
    assert_eq!(sha256_hex(&bytes), sha256_hex(STAGE1_ZIP));
}

#[tokio::test]
#[serial]
async fn archive_rejects_bad_access_identifiers_and_zip() {
    let app = TestApp::spawn().await;
    let admin = app
        .issue_user_token("ArchiveValidationAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "archive-validation-service")
        .await;
    let foreign = app
        .create_service_token(&admin, "archive-validation-foreign")
        .await;
    create_report(&app, &service).await;

    let foreign_response = upload_stage1(&app, &foreign, REPORT_ID, RECORDING_ID).await;
    assert_eq!(foreign_response.status(), reqwest::StatusCode::FORBIDDEN);
    let wrong_match = upload_zip(
        &app,
        &service,
        REPORT_ID,
        ALT_RECORDING_ID,
        RECORDING_ID,
        10020,
        STAGE1_ZIP,
        &sha256_hex(STAGE1_ZIP),
    )
    .await;
    assert_eq!(wrong_match.status(), reqwest::StatusCode::CONFLICT);
    let wrong_tick = upload_zip(
        &app,
        &service,
        REPORT_ID,
        MATCH_ID,
        RECORDING_ID,
        10021,
        STAGE1_ZIP,
        &sha256_hex(STAGE1_ZIP),
    )
    .await;
    assert_eq!(wrong_tick.status(), reqwest::StatusCode::CONFLICT);
    let negative_tick = upload_zip(
        &app,
        &service,
        REPORT_ID,
        MATCH_ID,
        RECORDING_ID,
        -1,
        STAGE1_ZIP,
        &sha256_hex(STAGE1_ZIP),
    )
    .await;
    assert_eq!(negative_tick.status(), reqwest::StatusCode::BAD_REQUEST);

    let second_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    create_report_with_id(&app, &service, second_id, None).await;
    let missing_tick = upload_stage1(&app, &service, second_id, RECORDING_ID).await;
    assert_eq!(missing_tick.status(), reqwest::StatusCode::CONFLICT);

    let empty_hash = sha256_hex(b"");
    let empty = upload_zip(
        &app,
        &service,
        REPORT_ID,
        MATCH_ID,
        RECORDING_ID,
        10020,
        b"",
        &empty_hash,
    )
    .await;
    assert_eq!(empty.status(), reqwest::StatusCode::BAD_REQUEST);
    let damaged_bytes = b"not-a-zip";
    let damaged = upload_zip(
        &app,
        &service,
        REPORT_ID,
        MATCH_ID,
        RECORDING_ID,
        10020,
        damaged_bytes,
        &sha256_hex(damaged_bytes),
    )
    .await;
    assert_eq!(damaged.status(), reqwest::StatusCode::BAD_REQUEST);
    let wrong_hash = upload_zip(
        &app,
        &service,
        REPORT_ID,
        MATCH_ID,
        RECORDING_ID,
        10020,
        STAGE1_ZIP,
        &"0".repeat(64),
    )
    .await;
    assert_eq!(wrong_hash.status(), reqwest::StatusCode::BAD_REQUEST);

    let invalid_metadata =
        flashback_metadata(3600).replace("\"total_ticks\":3600", "\"total_ticks\":3599");
    let invalid_zip = make_flashback_zip(&invalid_metadata, b"chunk");
    let invalid = upload_zip(
        &app,
        &service,
        REPORT_ID,
        MATCH_ID,
        RECORDING_ID,
        10020,
        &invalid_zip,
        &sha256_hex(&invalid_zip),
    )
    .await;
    assert_eq!(invalid.status(), reqwest::StatusCode::BAD_REQUEST);

    let wrong_type = app
        .client
        .put(app.url(&format!("/api/reports/{REPORT_ID}/archive/content")))
        .bearer_auth(&service)
        .header(reqwest::header::CONTENT_TYPE, "text/plain")
        .header("X-Match-Id", MATCH_ID)
        .header("X-Recording-Id", RECORDING_ID)
        .header("X-Record-Tick", "10020")
        .header("X-Archive-Sha256", sha256_hex(STAGE1_ZIP))
        .body(STAGE1_ZIP.to_vec())
        .send()
        .await
        .expect("wrong content type request");
    assert_eq!(
        wrong_type.status(),
        reqwest::StatusCode::UNSUPPORTED_MEDIA_TYPE
    );

    let missing_header = app
        .client
        .put(app.url(&format!("/api/reports/{REPORT_ID}/archive/content")))
        .bearer_auth(&service)
        .header(reqwest::header::CONTENT_TYPE, "application/zip")
        .body(STAGE1_ZIP.to_vec())
        .send()
        .await
        .expect("missing header request");
    assert_eq!(missing_header.status(), reqwest::StatusCode::BAD_REQUEST);

    let too_large = app
        .client
        .put(app.url(&format!("/api/reports/{REPORT_ID}/archive/content")))
        .bearer_auth(&service)
        .header(reqwest::header::CONTENT_TYPE, "application/zip")
        .header(
            reqwest::header::CONTENT_LENGTH,
            (ARCHIVE_MAX_BYTES + 1).to_string(),
        )
        .header("X-Match-Id", MATCH_ID)
        .header("X-Recording-Id", RECORDING_ID)
        .header("X-Record-Tick", "10020")
        .header("X-Archive-Sha256", sha256_hex(STAGE1_ZIP))
        .body(STAGE1_ZIP.to_vec())
        .send()
        .await
        .expect("too large request");
    assert_eq!(too_large.status(), reqwest::StatusCode::PAYLOAD_TOO_LARGE);

    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await;
    assert!(detail.status().is_success());
    let detail: serde_json::Value = detail.json().await.expect("detail JSON");
    assert_eq!(detail["archive"]["ready"], false);
}

#[tokio::test]
#[serial]
async fn archive_concurrent_identical_and_conflicting_uploads() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ArchiveRaceAdmin", true, &[]).await;
    let service = app
        .create_service_token(&admin, "archive-race-service")
        .await;
    create_report(&app, &service).await;

    let barrier = Arc::new(Barrier::new(9));
    let mut tasks = Vec::new();
    for index in 0..8 {
        tasks.push(spawn_upload(
            &app,
            &service,
            REPORT_ID,
            RECORDING_ID,
            STAGE1_ZIP.to_vec(),
            barrier.clone(),
            if index == 0 { "first" } else { "same" },
        ));
    }
    barrier.wait().await;
    for task in tasks {
        let (_, status) = task.await.expect("join identical upload");
        assert!(status.is_success(), "identical upload status: {status}");
    }
    assert_eq!(app.s3_keys().await.len(), 1);

    let alternate = make_flashback_zip(&flashback_metadata(3600), b"alternate-race");
    let second_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    create_report_with_id(&app, &service, second_id, Some(10020)).await;
    let barrier = Arc::new(Barrier::new(3));
    let first = spawn_upload(
        &app,
        &service,
        second_id,
        RECORDING_ID,
        STAGE1_ZIP.to_vec(),
        barrier.clone(),
        "stage1",
    );
    let second = spawn_upload(
        &app,
        &service,
        second_id,
        RECORDING_ID,
        alternate.clone(),
        barrier.clone(),
        "alternate",
    );
    barrier.wait().await;
    let results = vec![
        first.await.expect("join first conflicting upload"),
        second.await.expect("join second conflicting upload"),
    ];
    assert_eq!(
        results
            .iter()
            .filter(|(_, status)| status.is_success())
            .count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|(_, status)| *status == reqwest::StatusCode::CONFLICT)
            .count(),
        1
    );
    assert_eq!(app.s3_keys().await.len(), 2);
    let winner = results
        .iter()
        .find(|(_, status)| status.is_success())
        .map(|(label, _)| *label)
        .expect("winner");
    let downloaded = app
        .get_json(
            &format!("/api/admin/reports/{second_id}/archive"),
            &admin.access_token,
        )
        .await
        .bytes()
        .await
        .expect("winner ZIP");
    if winner == "stage1" {
        assert_eq!(downloaded.as_ref(), STAGE1_ZIP);
    } else {
        assert_eq!(downloaded.as_ref(), alternate.as_slice());
    }

    let third_id = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
    create_report_with_id(&app, &service, third_id, Some(10020)).await;
    let barrier = Arc::new(Barrier::new(3));
    let first = spawn_upload(
        &app,
        &service,
        third_id,
        RECORDING_ID,
        STAGE1_ZIP.to_vec(),
        barrier.clone(),
        RECORDING_ID,
    );
    let second = spawn_upload(
        &app,
        &service,
        third_id,
        ALT_RECORDING_ID,
        STAGE1_ZIP.to_vec(),
        barrier.clone(),
        ALT_RECORDING_ID,
    );
    barrier.wait().await;
    let results = vec![
        first.await.expect("join first recording upload"),
        second.await.expect("join second recording upload"),
    ];
    assert_eq!(
        results
            .iter()
            .filter(|(_, status)| status.is_success())
            .count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|(_, status)| *status == reqwest::StatusCode::CONFLICT)
            .count(),
        1
    );
    assert_eq!(app.s3_keys().await.len(), 3);
    let winner = results
        .iter()
        .find(|(_, status)| status.is_success())
        .map(|(label, _)| *label)
        .expect("recording winner");
    assert_eq!(
        report_model(&app, third_id).await.recording_id,
        Some(Uuid::parse_str(winner).expect("winner UUID"))
    );
}

#[tokio::test]
#[serial]
async fn archive_storage_and_database_failures_allow_retry() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ArchiveFailureAdmin", true, &[]).await;
    let service = app
        .create_service_token(&admin, "archive-failure-service")
        .await;
    create_report(&app, &service).await;

    app.fail_s3_put().await;
    let failed = upload_stage1(&app, &service, REPORT_ID, RECORDING_ID).await;
    assert_eq!(failed.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);
    assert!(!auth::services::reports::archive_binding_confirmed(
        &report_model(&app, REPORT_ID).await
    ));
    assert!(app.s3_keys().await.is_empty());

    app.reset_s3_failures().await;
    let retried = upload_stage1(&app, &service, REPORT_ID, RECORDING_ID).await;
    assert!(retried.status().is_success());
    app.fail_s3_get().await;
    let download_failed = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/archive"),
            &admin.access_token,
        )
        .await;
    assert_eq!(
        download_failed.status(),
        reqwest::StatusCode::SERVICE_UNAVAILABLE
    );
    app.reset_s3_failures().await;
    let downloaded = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/archive"),
            &admin.access_token,
        )
        .await;
    assert!(downloaded.status().is_success());

    let second_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    create_report_with_id(&app, &service, second_id, Some(10020)).await;
    app.db
        .execute(Statement::from_string(
            DatabaseBackend::Sqlite,
            "CREATE TRIGGER fail_archive_binding BEFORE UPDATE ON player_report BEGIN SELECT RAISE(FAIL, 'synthetic archive DB failure'); END".to_string(),
        ))
        .await
        .expect("create failure trigger");
    let db_failed = upload_stage1(&app, &service, second_id, RECORDING_ID).await;
    assert_eq!(
        db_failed.status(),
        reqwest::StatusCode::INTERNAL_SERVER_ERROR
    );
    assert!(!auth::services::reports::archive_binding_confirmed(
        &report_model(&app, second_id).await
    ));
    assert_eq!(app.s3_keys().await.len(), 1);

    app.db
        .execute(Statement::from_string(
            DatabaseBackend::Sqlite,
            "DROP TRIGGER fail_archive_binding".to_string(),
        ))
        .await
        .expect("drop failure trigger");
    let retried = upload_stage1(&app, &service, second_id, RECORDING_ID).await;
    assert!(
        retried.status().is_success(),
        "{}",
        retried.text().await.unwrap_or_default()
    );
    assert_eq!(app.s3_keys().await.len(), 2);
}

#[tokio::test]
#[serial]
async fn legacy_ready_is_not_downloadable_or_overwritable() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ArchiveLegacyAdmin", true, &[]).await;
    let service = app
        .create_service_token(&admin, "archive-legacy-service")
        .await;
    create_report(&app, &service).await;
    let model = report_model(&app, REPORT_ID).await;
    let mut active: PlayerReportActiveModel = model.into();
    active.archive_status = Set("READY".to_string());
    active.archive_s3_key = Set(Some("legacy/private-object.zip".to_string()));
    active.archive_confirmed_at = Set(None);
    active.update(&app.db).await.expect("seed legacy row");

    let detail = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}"),
            &admin.access_token,
        )
        .await
        .json::<serde_json::Value>()
        .await
        .expect("legacy detail");
    assert_eq!(detail["archive"]["status"], "READY");
    assert_eq!(detail["archive"]["ready"], false);
    assert!(detail["archive"]["error"].as_str().is_some());
    let download = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/archive"),
            &admin.access_token,
        )
        .await;
    assert_eq!(download.status(), reqwest::StatusCode::CONFLICT);
    let upload = upload_stage1(&app, &service, REPORT_ID, RECORDING_ID).await;
    assert_eq!(upload.status(), reqwest::StatusCode::CONFLICT);
    assert_eq!(
        report_model(&app, REPORT_ID)
            .await
            .archive_s3_key
            .as_deref(),
        Some("legacy/private-object.zip")
    );
    assert!(app.s3_keys().await.is_empty());
}

#[tokio::test]
#[serial]
async fn archive_multipart_large_files_race_and_repeat() {
    let app = TestApp::spawn().await;
    let admin = app
        .issue_user_token("ArchiveMultipartAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "archive-multipart-service")
        .await;
    create_report(&app, &service).await;
    let first_bytes = make_flashback_zip(&flashback_metadata(1), &vec![0x5A; 16 * 1024 * 1024]);
    assert!(first_bytes.len() > 8 * 1024 * 1024);

    let barrier = Arc::new(Barrier::new(3));
    let first = spawn_upload(
        &app,
        &service,
        REPORT_ID,
        RECORDING_ID,
        first_bytes.clone(),
        barrier.clone(),
        "first",
    );
    let second = spawn_upload(
        &app,
        &service,
        REPORT_ID,
        RECORDING_ID,
        first_bytes.clone(),
        barrier.clone(),
        "second",
    );
    barrier.wait().await;
    let results = vec![
        first.await.expect("join first multipart"),
        second.await.expect("join second multipart"),
    ];
    assert_eq!(
        results
            .iter()
            .filter(|(_, status)| status.is_success())
            .count(),
        2,
        "multipart results: {results:?}"
    );
    assert_eq!(
        results
            .iter()
            .filter(|(_, status)| *status == reqwest::StatusCode::CONFLICT)
            .count(),
        0,
        "multipart results: {results:?}"
    );
    let expected = &first_bytes;

    let stats = app.s3_stats().await;
    assert_eq!(stats["multipartCompletions"], 1);
    assert_eq!(stats["multipartAborts"], 1);
    assert_eq!(stats["checksumValidated"], true);
    assert_eq!(app.s3_keys().await.len(), 1);

    let repeated = upload_zip(
        &app,
        &service,
        REPORT_ID,
        MATCH_ID,
        RECORDING_ID,
        10020,
        expected,
        &sha256_hex(expected),
    )
    .await;
    assert!(repeated.status().is_success());
    let stats = app.s3_stats().await;
    assert_eq!(stats["multipartCompletions"], 1);
    assert_eq!(stats["multipartAborts"], 1);

    let downloaded = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/archive"),
            &admin.access_token,
        )
        .await
        .bytes()
        .await
        .expect("multipart download");
    assert_eq!(downloaded.as_ref(), expected.as_slice());
    assert_eq!(sha256_hex(&downloaded), sha256_hex(expected));
}

#[tokio::test]
#[serial]
async fn scoped_uploader_allows_only_archive_puts_and_rotation() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ScopedUploaderAdmin", true, &[]).await;
    let owner = app
        .create_service_token(&admin, "scoped-owner-service")
        .await;
    create_report(&app, &owner).await;
    let (uploader_id, uploader) =
        create_archive_uploader(&app, &admin, "scoped-owner-service").await;

    let create_denied = app
        .post_json("/api/reports", &uploader, report_body())
        .await;
    assert_eq!(create_denied.status(), reqwest::StatusCode::FORBIDDEN);
    let tick_denied = app
        .put_json(
            &format!("/api/reports/{REPORT_ID}/record-tick"),
            &uploader,
            serde_json::json!({"recordTick": 10020}),
        )
        .await;
    assert_eq!(tick_denied.status(), reqwest::StatusCode::FORBIDDEN);
    let delivery_denied = app
        .put_json(
            &format!("/api/reports/{REPORT_ID}/checks/reporter/delivery"),
            &uploader,
            serde_json::json!({"status": "BUSY", "checkId": null}),
        )
        .await;
    assert_eq!(delivery_denied.status(), reqwest::StatusCode::FORBIDDEN);
    let littlemice_denied = app
        .post_json(
            "/api/littlemice/checks",
            &uploader,
            serde_json::json!({"playerUuid": REPORTER}),
        )
        .await;
    assert_eq!(littlemice_denied.status(), reqwest::StatusCode::FORBIDDEN);
    let admin_denied = app.get_json("/api/admin/reports", &uploader).await;
    assert_eq!(admin_denied.status(), reqwest::StatusCode::FORBIDDEN);

    let processing = app
        .put_json(
            &format!("/api/reports/{REPORT_ID}/archive"),
            &uploader,
            serde_json::json!({"status": "PROCESSING", "storageKey": null}),
        )
        .await;
    assert!(processing.status().is_success());
    for _ in 0..2 {
        let uploaded = upload_stage1(&app, &uploader, REPORT_ID, RECORDING_ID).await;
        assert!(
            uploaded.status().is_success(),
            "{}",
            uploaded.text().await.unwrap_or_default()
        );
    }
    let conflict = upload_stage1(&app, &uploader, REPORT_ID, ALT_RECORDING_ID).await;
    assert_eq!(conflict.status(), reqwest::StatusCode::CONFLICT);
    let downloaded = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/archive"),
            &admin.access_token,
        )
        .await
        .bytes()
        .await
        .expect("scoped uploader download");
    assert_eq!(downloaded.as_ref(), STAGE1_ZIP);
    assert_eq!(sha256_hex(&downloaded), sha256_hex(STAGE1_ZIP));

    let (rotated_id, rotated) = rotate_archive_uploader(&app, &admin, &uploader_id).await;
    let second_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    create_report_with_id(&app, &owner, second_id, Some(10020)).await;
    let old_denied = upload_stage1(&app, &uploader, second_id, RECORDING_ID).await;
    assert_eq!(old_denied.status(), reqwest::StatusCode::FORBIDDEN);
    let rotated_allowed = upload_stage1(&app, &rotated, second_id, RECORDING_ID).await;
    assert!(
        rotated_allowed.status().is_success(),
        "{}",
        rotated_allowed.text().await.unwrap_or_default()
    );

    let revoked = app
        .post_json(
            &format!("/api/admin/report-archive-uploaders/{rotated_id}/revoke"),
            &admin.access_token,
            serde_json::json!({"reason": "synthetic revoke"}),
        )
        .await;
    assert!(revoked.status().is_success());
    let third_id = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
    create_report_with_id(&app, &owner, third_id, Some(10020)).await;
    let rotated_revoked = upload_stage1(&app, &rotated, third_id, RECORDING_ID).await;
    assert_eq!(rotated_revoked.status(), reqwest::StatusCode::FORBIDDEN);
}

#[tokio::test]
#[serial]
async fn scoped_uploader_rejects_foreign_owner_and_preserves_proxy_and_admin_auth() {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("ScopedForeignAdmin", true, &[]).await;
    let user = app.issue_user_token("ScopedForeignUser", false, &[]).await;
    let owner = app
        .create_service_token(&admin, "scoped-foreign-owner")
        .await;
    let other_owner = app.create_service_token(&admin, "scoped-other-owner").await;
    create_report(&app, &owner).await;
    let (_, foreign_uploader) = create_archive_uploader(&app, &admin, "scoped-other-owner").await;

    let foreign = upload_stage1(&app, &foreign_uploader, REPORT_ID, RECORDING_ID).await;
    assert_eq!(foreign.status(), reqwest::StatusCode::FORBIDDEN);
    let malformed = upload_stage1(&app, "svca_invalid", REPORT_ID, RECORDING_ID).await;
    assert_eq!(malformed.status(), reqwest::StatusCode::FORBIDDEN);

    for status in ["FAILED", "UNAVAILABLE"] {
        let proxy_status = app
            .put_json(
                &format!("/api/reports/{REPORT_ID}/archive"),
                &owner,
                serde_json::json!({"status": status, "storageKey": null}),
            )
            .await;
        assert!(proxy_status.status().is_success());
    }
    let other_report = app
        .post_json("/api/reports", &other_owner, report_body())
        .await;
    assert_eq!(other_report.status(), reqwest::StatusCode::FORBIDDEN);

    let admin_denied = app
        .post_json(
            "/api/admin/report-archive-uploaders",
            &user.access_token,
            serde_json::json!({"ownerSystemName": "scoped-foreign-owner"}),
        )
        .await;
    assert_eq!(admin_denied.status(), reqwest::StatusCode::FORBIDDEN);
    let service_denied = app
        .post_json(
            "/api/admin/report-archive-uploaders",
            &owner,
            serde_json::json!({"ownerSystemName": "scoped-foreign-owner"}),
        )
        .await;
    assert_eq!(service_denied.status(), reqwest::StatusCode::FORBIDDEN);

    let duplicate_system = app
        .post_json(
            "/api/admin/service-tokens",
            &admin.access_token,
            serde_json::json!({"systemName": "scoped-foreign-owner"}),
        )
        .await;
    assert_eq!(duplicate_system.status(), reqwest::StatusCode::BAD_REQUEST);
}
