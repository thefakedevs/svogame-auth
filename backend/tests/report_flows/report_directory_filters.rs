use super::*;
use auth::entities::{PlayerReportCheckActiveModel, ServiceToken, ServiceTokenColumn};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use serde_json::Value;

const DIRECTORY_REPORT_COUNT: usize = 40;
const DIRECTORY_SERVICE: &str = "directory-a0-service";
const FOREIGN_SERVICE: &str = "directory-a0-foreign";

#[derive(Clone, Copy)]
enum MaterialSeed {
    NotRequested,
    Ready,
    PassedWithoutScreenshot,
    Pending,
    PlayerMismatch,
    ReportCheckPlayerMismatch,
    ReportCheckOwnerMismatch,
    LittlemiceOwnerMismatch,
    MissingLittlemice,
    MissingReportCheck,
}

fn synthetic_uuid(index: usize, family: u8) -> Uuid {
    // Interspersed non-zero digits keep short, zero-only UUID searches unambiguous.
    let suffix = 0x1a2b3c4d5e6f_usize + index;
    Uuid::parse_str(&format!(
        "{index:08x}-6{family:x}00-4{family:x}00-8{family:x}00-{suffix:012x}"
    ))
    .expect("deterministic synthetic UUID")
}

fn report_id(index: usize) -> Uuid {
    synthetic_uuid(index, 0)
}

fn participant_uuid(index: usize, role: &str) -> Uuid {
    synthetic_uuid(index, if role == "reporter" { 2 } else { 3 })
}

fn report_check_id(index: usize, role: &str) -> Uuid {
    synthetic_uuid(index, if role == "reporter" { 4 } else { 5 })
}

fn littlemice_id(index: usize, role: &str) -> Uuid {
    synthetic_uuid(index, if role == "reporter" { 6 } else { 7 })
}

fn submitted_at(index: usize) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2027-01-01T00:00:00Z")
        .expect("directory base timestamp")
        .with_timezone(&Utc)
        + Duration::minutes((index / 2) as i64)
}

fn date_param(index: usize) -> String {
    submitted_at(index).to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn archive_key(index: usize) -> String {
    format!("private/directory-a0/{index}/secret-archive.zip")
}

fn archive_sha(index: usize) -> String {
    format!("{:064x}", 0xabc000 + index)
}

fn reporter_name(index: usize) -> String {
    match index {
        7 => "DirectoryAlphaReporter".to_string(),
        11 => "DirectoryLiteral%Name".to_string(),
        12 => "DirectoryLiteralXName".to_string(),
        13 => "DirectoryLiteral_Name".to_string(),
        14 => "DirectoryLiteralZName".to_string(),
        _ => format!("DirectoryReporter{index:02}"),
    }
}

fn reported_name(index: usize) -> String {
    if index == 9 {
        "DirectoryBetaReported".to_string()
    } else {
        format!("DirectoryReported{index:02}")
    }
}

fn material_seed(index: usize, role: &str) -> MaterialSeed {
    match (index, role) {
        (20..=23, _) => MaterialSeed::Ready,
        (24, "reporter") | (25, "reported") | (26, "reporter") | (27, "reported") => {
            MaterialSeed::Ready
        }
        (26, "reported") => MaterialSeed::PassedWithoutScreenshot,
        (27, "reporter") | (32, "reporter") => MaterialSeed::PlayerMismatch,
        (28, "reporter") => MaterialSeed::LittlemiceOwnerMismatch,
        (29, "reporter") => MaterialSeed::ReportCheckPlayerMismatch,
        (29, "reported") | (33, "reporter") => MaterialSeed::MissingReportCheck,
        (30, "reporter") => MaterialSeed::MissingLittlemice,
        (31, "reporter") => MaterialSeed::PassedWithoutScreenshot,
        (31, "reported") => MaterialSeed::Pending,
        (32, "reported") => MaterialSeed::ReportCheckOwnerMismatch,
        _ => MaterialSeed::NotRequested,
    }
}

async fn seed_directory_reports(app: &TestApp, service_token_id: Uuid) {
    let mut reports = Vec::with_capacity(DIRECTORY_REPORT_COUNT);
    let mut checks = Vec::with_capacity(DIRECTORY_REPORT_COUNT * 2);
    let mut littlemice = Vec::new();

    for index in 0..DIRECTORY_REPORT_COUNT {
        let submitted_at = submitted_at(index);
        let mut archive_status = "PENDING";
        let mut recording_id = None;
        let mut archive_s3_key = None;
        let mut archive_sha256 = None;
        let mut archive_size_bytes = None;
        let mut archive_confirmed_at = None;

        match index {
            5 | 15 => archive_status = "PROCESSING",
            6 | 16 => archive_status = "FAILED",
            7 | 17 => archive_status = "UNAVAILABLE",
            8 | 18 => {
                archive_status = "READY";
                recording_id = Some(synthetic_uuid(index, 8));
                archive_s3_key = Some(archive_key(index));
                archive_sha256 = Some(archive_sha(index));
                archive_size_bytes = Some(if index == 8 { 155_686 } else { 42 });
                archive_confirmed_at = Some(submitted_at + Duration::seconds(1));
            }
            9 => {
                // Legacy READY has a key but no confirmed binding.
                archive_status = "READY";
                archive_s3_key = Some(archive_key(index));
            }
            10..=14 => {
                // Each row lacks exactly one field required for confirmed READY.
                archive_status = "READY";
                recording_id = Some(synthetic_uuid(index, 8));
                archive_s3_key = Some(archive_key(index));
                archive_sha256 = Some(archive_sha(index));
                archive_size_bytes = Some(1_000 + index as i64);
                archive_confirmed_at = Some(submitted_at + Duration::seconds(1));
                match index {
                    10 => recording_id = None,
                    11 => archive_s3_key = None,
                    12 => archive_sha256 = None,
                    13 => archive_size_bytes = None,
                    14 => archive_confirmed_at = None,
                    _ => unreachable!(),
                }
            }
            _ => {}
        }

        reports.push(PlayerReportActiveModel {
            id: Set(report_id(index)),
            match_id: Set(synthetic_uuid(index, 1)),
            reporter_uuid: Set(participant_uuid(index, "reporter")),
            reporter_name: Set(reporter_name(index)),
            reporter_team: Set("red".to_string()),
            reported_uuid: Set(participant_uuid(index, "reported")),
            reported_name: Set(reported_name(index)),
            reported_team: Set("blue".to_string()),
            map_name: Set(format!("directory-map-{index:02}")),
            mode_name: Set("directory-duel".to_string()),
            reason: Set(format!("deterministic synthetic report {index:02}")),
            submitted_at: Set(submitted_at),
            record_tick: Set(Some(10_000 + index as i64)),
            service_token_id: Set(service_token_id),
            service_system_name: Set(DIRECTORY_SERVICE.to_string()),
            recording_id: Set(recording_id),
            review_status: Set("PENDING".into()),
            archive_status: Set(archive_status.to_string()),
            archive_error: Set(None),
            archive_s3_key: Set(archive_s3_key),
            archive_sha256: Set(archive_sha256),
            archive_size_bytes: Set(archive_size_bytes),
            archive_confirmed_at: Set(archive_confirmed_at),
            archive_updated_at: Set(submitted_at),
            created_at: Set(submitted_at),
            updated_at: Set(submitted_at),
        });

        for role in ["reporter", "reported"] {
            let seed = material_seed(index, role);
            if matches!(seed, MaterialSeed::MissingReportCheck) {
                continue;
            }

            let participant = participant_uuid(index, role);
            let linked_id = littlemice_id(index, role);
            let mut check_player = participant;
            let mut check_owner = DIRECTORY_SERVICE.to_string();
            let mut check_id = None;
            let mut delivery_status = "NOT_REQUESTED";

            if !matches!(seed, MaterialSeed::NotRequested) {
                check_id = Some(linked_id);
                delivery_status = "ACCEPTED";
            }
            if matches!(seed, MaterialSeed::ReportCheckPlayerMismatch) {
                check_player = synthetic_uuid(index, 9);
            }
            if matches!(seed, MaterialSeed::ReportCheckOwnerMismatch) {
                check_owner = FOREIGN_SERVICE.to_string();
            }

            checks.push(PlayerReportCheckActiveModel {
                id: Set(report_check_id(index, role)),
                report_id: Set(report_id(index)),
                player_role: Set(role.to_string()),
                player_uuid: Set(check_player),
                check_id: Set(check_id),
                delivery_status: Set(delivery_status.to_string()),
                failure_reason: Set(None),
                service_token_id: Set(service_token_id),
                service_system_name: Set(check_owner.clone()),
                created_at: Set(submitted_at),
                updated_at: Set(submitted_at),
            });

            if matches!(
                seed,
                MaterialSeed::NotRequested
                    | MaterialSeed::MissingLittlemice
                    | MaterialSeed::MissingReportCheck
            ) {
                continue;
            }

            let littlemice_player = if matches!(seed, MaterialSeed::PlayerMismatch) {
                synthetic_uuid(index, 9)
            } else {
                check_player
            };
            let littlemice_owner = if matches!(seed, MaterialSeed::LittlemiceOwnerMismatch) {
                FOREIGN_SERVICE.to_string()
            } else {
                check_owner
            };
            let status = if matches!(seed, MaterialSeed::Pending) {
                "pending"
            } else {
                "passed"
            };
            let screenshot = if matches!(seed, MaterialSeed::PassedWithoutScreenshot) {
                None
            } else {
                Some(format!("private/directory-a0/screenshots/{linked_id}.png"))
            };
            let has_screenshot = screenshot.is_some();
            littlemice.push(LittlemiceCheckActiveModel {
                id: Set(linked_id),
                player_uuid: Set(littlemice_player),
                service_token_id: Set(service_token_id),
                service_system_name: Set(littlemice_owner),
                status: Set(status.to_string()),
                failure_reason: Set(None),
                push_token_hash: Set(None),
                push_token_expires_at: Set(submitted_at + Duration::hours(1)),
                requested_at: Set(submitted_at),
                received_at: Set(Some(submitted_at)),
                completed_at: Set(Some(submitted_at)),
                screenshot_s3_key: Set(screenshot),
                screenshot_content_type: Set(has_screenshot.then(|| "image/png".to_string())),
                screenshot_size_bytes: Set(has_screenshot.then_some(128)),
                screenshot2_s3_key: Set(None),
                screenshot2_content_type: Set(None),
                screenshot2_size_bytes: Set(None),
                log_s3_key: Set(None),
                log_content_type: Set(None),
                log_size_bytes: Set(None),
                client_info_text: Set(None),
                client_info_size_bytes: Set(None),
                created_at: Set(submitted_at),
                updated_at: Set(submitted_at),
            });
        }
    }

    PlayerReport::insert_many(reports)
        .exec_without_returning(&app.db)
        .await
        .expect("seed deterministic directory reports");
    PlayerReportCheck::insert_many(checks)
        .exec_without_returning(&app.db)
        .await
        .expect("seed deterministic directory report checks");
    LittlemiceCheck::insert_many(littlemice)
        .exec_without_returning(&app.db)
        .await
        .expect("seed deterministic LittleMice checks");

    assert_eq!(
        PlayerReport::find()
            .count(&app.db)
            .await
            .expect("count seeded directory reports"),
        DIRECTORY_REPORT_COUNT as u64
    );
}

async fn spawn_directory_fixture() -> (TestApp, common::IssuedUser, String) {
    let app = TestApp::spawn().await;
    let admin = app.issue_user_token("DirectoryA0Admin", true, &[]).await;
    let service = app.create_service_token(&admin, DIRECTORY_SERVICE).await;
    let service_model = ServiceToken::find()
        .filter(ServiceTokenColumn::SystemName.eq(DIRECTORY_SERVICE))
        .one(&app.db)
        .await
        .expect("load directory service token")
        .expect("directory service token exists");
    seed_directory_reports(&app, service_model.id).await;
    (app, admin, service)
}

async fn list_directory(app: &TestApp, token: &str, query: &str) -> Value {
    let path = if query.is_empty() {
        "/api/admin/reports".to_string()
    } else {
        format!("/api/admin/reports?{query}")
    };
    let response = app.get_json(&path, token).await;
    assert!(
        response.status().is_success(),
        "GET {path} failed: {}",
        response.text().await.unwrap_or_default()
    );
    response.json().await.expect("directory list JSON")
}

async fn get_navigation(app: &TestApp, token: &str, index: usize, query: &str) -> Value {
    let path = format!("/api/admin/reports/{}/navigation?{query}", report_id(index));
    let response = app.get_json(&path, token).await;
    assert!(
        response.status().is_success(),
        "GET {path} failed: {}",
        response.text().await.unwrap_or_default()
    );
    response.json().await.expect("directory navigation JSON")
}

fn expected_ids(indices: &[usize]) -> Vec<String> {
    indices
        .iter()
        .map(|index| report_id(*index).to_string())
        .collect()
}

fn actual_ids(body: &Value) -> Vec<String> {
    body["items"]
        .as_array()
        .expect("directory items")
        .iter()
        .map(|item| item["id"].as_str().expect("directory item ID").to_string())
        .collect()
}

fn assert_item_ids(body: &Value, indices: &[usize]) {
    assert_eq!(actual_ids(body), expected_ids(indices), "report IDs/order");
}

fn directory_item<'a>(body: &'a Value, index: usize) -> &'a Value {
    let id = report_id(index).to_string();
    body["items"]
        .as_array()
        .expect("directory items")
        .iter()
        .find(|item| item["id"].as_str() == Some(id.as_str()))
        .unwrap_or_else(|| panic!("missing directory item {id}"))
}

fn directory_check<'a>(item: &'a Value, role: &str) -> &'a Value {
    item["checks"]
        .as_array()
        .expect("compact checks")
        .iter()
        .find(|check| check["role"] == role)
        .unwrap_or_else(|| panic!("missing {role} check"))
}

fn assert_navigation(body: &Value, previous: Option<usize>, next: Option<usize>) {
    let previous = previous.map(|index| report_id(index).to_string());
    let next = next.map(|index| report_id(index).to_string());
    assert_eq!(body["previousId"].as_str(), previous.as_deref());
    assert_eq!(body["nextId"].as_str(), next.as_deref());
    assert_eq!(
        body.as_object()
            .expect("navigation object")
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from(["previousId", "nextId"])
    );
}

#[tokio::test]
#[serial]
async fn directory_compatibility_and_global_case_insensitive_search() {
    let (app, admin, _) = spawn_directory_fixture().await;

    let default = list_directory(&app, &admin.access_token, "").await;
    assert_eq!(default["total"], DIRECTORY_REPORT_COUNT as u64);
    assert_eq!(default["page"], 1);
    assert_eq!(default["perPage"], 20);
    assert_eq!(default["totalPages"], 2);
    let first_desc: Vec<usize> = (20..DIRECTORY_REPORT_COUNT).rev().collect();
    assert_item_ids(&default, &first_desc);

    let second = list_directory(&app, &admin.access_token, "page=2").await;
    let second_desc: Vec<usize> = (0..20).rev().collect();
    assert_item_ids(&second, &second_desc);

    let explicit = list_directory(&app, &admin.access_token, "sort=desc&materials=all").await;
    assert_eq!(default["items"], explicit["items"]);
    let blank = list_directory(
        &app,
        &admin.access_token,
        "q=%20%20%20&sort=desc&materials=all",
    )
    .await;
    assert_eq!(default["items"], blank["items"]);
    assert_eq!(blank["total"], DIRECTORY_REPORT_COUNT as u64);

    let ascending = list_directory(&app, &admin.access_token, "perPage=100&sort=asc").await;
    let all_ascending: Vec<usize> = (0..DIRECTORY_REPORT_COUNT).collect();
    assert_item_ids(&ascending, &all_ascending);

    let reporter = list_directory(&app, &admin.access_token, "q=%20alphaREPORT%20").await;
    assert_eq!(reporter["total"], 1);
    assert_item_ids(&reporter, &[7]);
    let reported = list_directory(&app, &admin.access_token, "q=BETAREP").await;
    assert_eq!(reported["total"], 1);
    assert_item_ids(&reported, &[9]);

    // Report zero is only on the last unfiltered page, but global filtering finds it.
    let unfiltered_first = list_directory(&app, &admin.access_token, "perPage=5&page=1").await;
    assert!(!actual_ids(&unfiltered_first).contains(&report_id(0).to_string()));
    let prefix = report_id(0).to_string()[..8].to_string();
    let by_prefix = list_directory(
        &app,
        &admin.access_token,
        &format!("q={prefix}&perPage=5&page=1"),
    )
    .await;
    assert_eq!(by_prefix["total"], 1);
    assert_eq!(by_prefix["totalPages"], 1);
    assert_item_ids(&by_prefix, &[0]);

    // SQL wildcard characters are literals, not patterns supplied by the caller.
    let percent = list_directory(&app, &admin.access_token, "q=DirectoryLiteral%25Name").await;
    assert_item_ids(&percent, &[11]);
    assert_eq!(percent["total"], 1);
    let underscore = list_directory(&app, &admin.access_token, "q=DirectoryLiteral%5FName").await;
    assert_item_ids(&underscore, &[13]);
    assert_eq!(underscore["total"], 1);

    let empty = list_directory(
        &app,
        &admin.access_token,
        "q=no-such-directory-player&page=2&perPage=5",
    )
    .await;
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["totalPages"], 0);
    assert_eq!(empty["page"], 2);
    assert!(empty["items"].as_array().expect("empty items").is_empty());
}

#[tokio::test]
#[serial]
async fn directory_dates_tie_order_and_combined_totals_precede_pagination() {
    let (app, admin, _) = spawn_directory_fixture().await;

    let inclusive_exclusive = format!(
        "from={}&to={}&sort=asc&perPage=100",
        date_param(10),
        date_param(12)
    );
    let bounded = list_directory(&app, &admin.access_token, &inclusive_exclusive).await;
    assert_eq!(bounded["total"], 2);
    assert_item_ids(&bounded, &[10, 11]);

    let descending = list_directory(
        &app,
        &admin.access_token,
        &format!(
            "from={}&to={}&sort=desc&perPage=100",
            date_param(10),
            date_param(12)
        ),
    )
    .await;
    // Both rows have the same timestamp, so ID is the deterministic tie-breaker.
    assert_eq!(submitted_at(10), submitted_at(11));
    assert_item_ids(&descending, &[11, 10]);

    let to_only = list_directory(
        &app,
        &admin.access_token,
        &format!("to={}&sort=asc&perPage=100", date_param(2)),
    )
    .await;
    assert_item_ids(&to_only, &[0, 1]);
    let from_only = list_directory(
        &app,
        &admin.access_token,
        &format!("from={}&sort=asc&perPage=100", date_param(38)),
    )
    .await;
    assert_item_ids(&from_only, &[38, 39]);

    let combined = format!(
        "q=DIRECTORY&from={}&to={}&materials=unavailable&archiveStatus=PENDING&sort=asc",
        date_param(0),
        date_param(20)
    );
    let page_two = list_directory(
        &app,
        &admin.access_token,
        &format!("{combined}&page=2&perPage=2"),
    )
    .await;
    assert_eq!(page_two["total"], 6);
    assert_eq!(page_two["totalPages"], 3);
    assert_eq!(page_two["page"], 2);
    assert_eq!(page_two["perPage"], 2);
    assert_item_ids(&page_two, &[2, 3]);

    let page_three = list_directory(
        &app,
        &admin.access_token,
        &format!("{combined}&page=3&perPage=2"),
    )
    .await;
    assert_eq!(page_three["total"], 6);
    assert_eq!(page_three["totalPages"], 3);
    assert_item_ids(&page_three, &[4, 19]);
}

#[tokio::test]
#[serial]
async fn directory_material_filters_use_participant_owner_and_missing_check_rules() {
    let (app, admin, _) = spawn_directory_fixture().await;

    let all = list_directory(
        &app,
        &admin.access_token,
        "perPage=100&sort=asc&materials=all",
    )
    .await;
    assert_eq!(all["total"], DIRECTORY_REPORT_COUNT as u64);
    assert_eq!(
        directory_check(directory_item(&all, 20), "reporter")["materialsStatus"],
        "READY"
    );
    assert_eq!(
        directory_check(directory_item(&all, 20), "reported")["materialsStatus"],
        "READY"
    );
    assert_eq!(
        directory_check(directory_item(&all, 24), "reporter")["materialsStatus"],
        "READY"
    );
    assert_eq!(
        directory_check(directory_item(&all, 24), "reported")["materialsStatus"],
        "NOT_REQUESTED"
    );
    assert_eq!(
        directory_check(directory_item(&all, 26), "reported")["materialsStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 27), "reporter")["materialsStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 27), "reported")["materialsStatus"],
        "READY"
    );

    // A passed screenshot owned by another service must not become READY.
    assert_eq!(
        directory_check(directory_item(&all, 28), "reporter")["materialsStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 29), "reporter")["materialsStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 29), "reported")["materialsStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 29), "reported")["deliveryStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 30), "reporter")["materialsStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 32), "reporter")["materialsStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 32), "reported")["materialsStatus"],
        "UNAVAILABLE"
    );
    assert_eq!(
        directory_check(directory_item(&all, 33), "reporter")["materialsStatus"],
        "UNAVAILABLE"
    );

    let ready = list_directory(
        &app,
        &admin.access_token,
        "materials=ready&sort=asc&perPage=100",
    )
    .await;
    assert_eq!(ready["total"], 4);
    assert_item_ids(&ready, &[20, 21, 22, 23]);

    let partial = list_directory(
        &app,
        &admin.access_token,
        "materials=partial&sort=asc&perPage=100",
    )
    .await;
    assert_eq!(partial["total"], 4);
    assert_item_ids(&partial, &[24, 25, 26, 27]);

    let unavailable = list_directory(
        &app,
        &admin.access_token,
        "materials=unavailable&sort=asc&perPage=100",
    )
    .await;
    let expected: Vec<usize> = (0..DIRECTORY_REPORT_COUNT)
        .filter(|index| !(20..28).contains(index))
        .collect();
    assert_eq!(unavailable["total"], 32);
    assert_item_ids(&unavailable, &expected);
}

#[tokio::test]
#[serial]
async fn directory_archive_filters_require_confirmed_binding_and_compact_dto_is_sanitized() {
    let (app, admin, _) = spawn_directory_fixture().await;

    let pending: Vec<usize> = (0..DIRECTORY_REPORT_COUNT)
        .filter(|index| !(5..=18).contains(index))
        .collect();
    assert_eq!(pending.len(), 26);
    for (status, expected) in [
        ("PENDING", pending),
        ("PROCESSING", vec![5, 15]),
        ("FAILED", vec![6, 16]),
        ("UNAVAILABLE", vec![7, 17]),
        ("READY", vec![8, 18]),
    ] {
        let body = list_directory(
            &app,
            &admin.access_token,
            &format!("archiveStatus={status}&sort=asc&perPage=100"),
        )
        .await;
        assert_eq!(body["total"], expected.len() as u64, "{status} total");
        assert_item_ids(&body, &expected);
    }

    let all = list_directory(&app, &admin.access_token, "perPage=100&sort=asc").await;
    for item in all["items"].as_array().expect("all directory items") {
        let archive = item["archive"].as_object().expect("compact archive");
        assert_eq!(archive.len(), 3);
        assert!(archive.contains_key("status"));
        assert!(archive.contains_key("ready"));
        assert!(archive.contains_key("sizeBytes"));
        assert_eq!(item["archiveStatus"], item["archive"]["status"]);
    }

    let confirmed = directory_item(&all, 8);
    assert_eq!(confirmed["archive"]["status"], "READY");
    assert_eq!(confirmed["archive"]["ready"], true);
    assert_eq!(confirmed["archive"]["sizeBytes"], 155_686);
    assert_eq!(directory_item(&all, 18)["archive"]["ready"], true);
    assert_eq!(directory_item(&all, 18)["archive"]["sizeBytes"], 42);

    // Legacy READY and every incomplete binding remain visible without filters, but not READY-ready.
    for index in 9..=14 {
        assert_eq!(directory_item(&all, index)["archive"]["status"], "READY");
        assert_eq!(directory_item(&all, index)["archive"]["ready"], false);
    }
    assert!(directory_item(&all, 9)["archive"]["sizeBytes"].is_null());
    assert_eq!(directory_item(&all, 5)["archive"]["ready"], false);
    assert!(directory_item(&all, 5)["archive"]["sizeBytes"].is_null());

    let serialized = serde_json::to_string(&all).expect("serialize directory list");
    for index in 8..=18 {
        assert!(!serialized.contains(&archive_key(index)));
        assert!(!serialized.contains(&archive_sha(index)));
    }
    assert!(!serialized.contains("private/directory-a0"));
    for forbidden in [
        "storageKey",
        "archiveS3Key",
        "archive_s3_key",
        "archiveSha256",
        "archive_sha256",
        "sha256",
        "signedUrl",
        "localPath",
        "serviceTokenId",
        "pushUrl",
    ] {
        assert!(!serialized.contains(forbidden), "leaked field {forbidden}");
    }
    assert!(
        app.s3_keys().await.is_empty(),
        "list tests must not upload ZIPs"
    );
}

#[tokio::test]
#[serial]
async fn directory_navigation_uses_the_same_filtered_order_across_page_boundaries() {
    let (app, admin, _) = spawn_directory_fixture().await;
    let filter = format!(
        "q=DIRECTORY&from={}&to={}&materials=unavailable&archiveStatus=PENDING",
        date_param(0),
        date_param(20)
    );
    let ascending = format!("{filter}&sort=asc");
    let descending = format!("{filter}&sort=desc");

    let asc_first = list_directory(
        &app,
        &admin.access_token,
        &format!("{ascending}&page=1&perPage=5"),
    )
    .await;
    assert_item_ids(&asc_first, &[0, 1, 2, 3, 4]);
    assert_eq!(asc_first["total"], 6);
    assert_eq!(asc_first["totalPages"], 2);
    let asc_second = list_directory(
        &app,
        &admin.access_token,
        &format!("{ascending}&page=2&perPage=5"),
    )
    .await;
    assert_item_ids(&asc_second, &[19]);

    assert_navigation(
        &get_navigation(&app, &admin.access_token, 0, &ascending).await,
        None,
        Some(1),
    );
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 2, &ascending).await,
        Some(1),
        Some(3),
    );
    // Index 4 -> 19 crosses the list's first/second page boundary.
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 4, &ascending).await,
        Some(3),
        Some(19),
    );
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 19, &ascending).await,
        Some(4),
        None,
    );

    let desc_first = list_directory(
        &app,
        &admin.access_token,
        &format!("{descending}&page=1&perPage=5"),
    )
    .await;
    assert_item_ids(&desc_first, &[19, 4, 3, 2, 1]);
    let desc_second = list_directory(
        &app,
        &admin.access_token,
        &format!("{descending}&page=2&perPage=5"),
    )
    .await;
    assert_item_ids(&desc_second, &[0]);

    assert_navigation(
        &get_navigation(&app, &admin.access_token, 19, &descending).await,
        None,
        Some(4),
    );
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 4, &descending).await,
        Some(19),
        Some(3),
    );
    // Index 1 -> 0 crosses the descending list's page boundary.
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 1, &descending).await,
        Some(2),
        Some(0),
    );
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 0, &descending).await,
        Some(1),
        None,
    );

    let tied = format!(
        "from={}&to={}&materials=all",
        date_param(10),
        date_param(12)
    );
    let tied_asc = format!("{tied}&sort=asc");
    let tied_desc = format!("{tied}&sort=desc");
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 10, &tied_asc).await,
        None,
        Some(11),
    );
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 11, &tied_asc).await,
        Some(10),
        None,
    );
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 11, &tied_desc).await,
        None,
        Some(10),
    );
    assert_navigation(
        &get_navigation(&app, &admin.access_token, 10, &tied_desc).await,
        Some(11),
        None,
    );

    let outside = get_navigation(&app, &admin.access_token, 8, "archiveStatus=PENDING").await;
    assert_navigation(&outside, None, None);
}

async fn create_directory_scoped_token(app: &TestApp, admin: &common::IssuedUser) -> String {
    let response = app
        .post_json(
            "/api/admin/report-archive-uploaders",
            &admin.access_token,
            serde_json::json!({
                "ownerSystemName": DIRECTORY_SERVICE,
                "description": "synthetic directory auth check"
            }),
        )
        .await;
    assert!(
        response.status().is_success(),
        "{}",
        response.text().await.unwrap_or_default()
    );
    let body = response
        .json::<Value>()
        .await
        .expect("scoped uploader JSON");
    body["plaintextToken"]
        .as_str()
        .expect("scoped plaintext token")
        .to_string()
}

async fn assert_directory_auth_denied(
    app: &TestApp,
    path: &str,
    ordinary: &str,
    service: &str,
    scoped: &str,
) {
    let guest = app.get_without_auth(path).await;
    assert_eq!(guest.status(), reqwest::StatusCode::UNAUTHORIZED, "{path}");
    let ordinary = app.get_json(path, ordinary).await;
    assert_eq!(ordinary.status(), reqwest::StatusCode::FORBIDDEN, "{path}");
    let service = app.get_json(path, service).await;
    assert_eq!(service.status(), reqwest::StatusCode::FORBIDDEN, "{path}");
    let scoped = app.get_json(path, scoped).await;
    assert_eq!(scoped.status(), reqwest::StatusCode::FORBIDDEN, "{path}");
}

#[tokio::test]
#[serial]
async fn directory_validation_auth_and_missing_navigation_are_enforced() {
    let (app, admin, service) = spawn_directory_fixture().await;
    let ordinary = app
        .issue_user_token("DirectoryA0Ordinary", false, &[])
        .await;
    let scoped = create_directory_scoped_token(&app, &admin).await;
    let navigation = format!("/api/admin/reports/{}/navigation?q=directory", report_id(0));

    assert_directory_auth_denied(
        &app,
        "/api/admin/reports?q=directory",
        &ordinary.access_token,
        &service,
        &scoped,
    )
    .await;
    assert_directory_auth_denied(&app, &navigation, &ordinary.access_token, &service, &scoped)
        .await;

    let missing = format!(
        "/api/admin/reports/{}/navigation?q=directory",
        synthetic_uuid(999, 0)
    );
    assert_directory_auth_denied(&app, &missing, &ordinary.access_token, &service, &scoped).await;
    let missing_admin = app.get_json(&missing, &admin.access_token).await;
    assert_eq!(missing_admin.status(), reqwest::StatusCode::NOT_FOUND);

    let invalid_queries = vec![
        format!("q={}", "x".repeat(129)),
        "from=not-a-date".to_string(),
        "to=2027-99-99T00%3A00%3A00Z".to_string(),
        format!("from={0}&to={0}", date_param(10)),
        format!("from={}&to={}", date_param(12), date_param(10)),
        "sort=ASC".to_string(),
        "materials=Ready".to_string(),
        "archiveStatus=ready".to_string(),
        "archiveStatus=ARCHIVED".to_string(),
    ];
    for query in invalid_queries {
        let list_path = format!("/api/admin/reports?{query}");
        let response = app.get_json(&list_path, &admin.access_token).await;
        assert_eq!(
            response.status(),
            reqwest::StatusCode::BAD_REQUEST,
            "list query: {query}"
        );

        let navigation_path = format!("/api/admin/reports/{}/navigation?{query}", report_id(0));
        let response = app.get_json(&navigation_path, &admin.access_token).await;
        assert_eq!(
            response.status(),
            reqwest::StatusCode::BAD_REQUEST,
            "navigation query: {query}"
        );
    }

    let longest_valid =
        list_directory(&app, &admin.access_token, &format!("q={}", "x".repeat(128))).await;
    assert_eq!(longest_valid["total"], 0);
    assert!(
        longest_valid["items"]
            .as_array()
            .expect("longest valid q items")
            .is_empty()
    );
}

#[tokio::test]
#[serial]
async fn directory_history_sources_and_sides_remain_independent_with_existing_faults() {
    let app = TestApp::spawn_with_report_providers(
        Some(Arc::new(SyntheticLibertyBansProvider {
            reported_unavailable: true,
        })),
        Some(Arc::new(FailingSiteAccountResolver)),
    )
    .await;
    let admin = app
        .issue_user_token("DirectoryHistoryIndependenceAdmin", true, &[])
        .await;
    let service = app
        .create_service_token(&admin, "directory-history-independence-service")
        .await;

    for (id, submitted, reporter, reported) in [
        (
            "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
            "2026-12-31T12:00:00Z",
            REPORTER,
            OTHER_PLAYER,
        ),
        (
            "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
            "2026-12-30T12:00:00Z",
            OTHER_PLAYER,
            REPORTED,
        ),
        (REPORT_ID, "2027-01-01T12:00:00Z", REPORTER, REPORTED),
    ] {
        let mut body = report_body();
        body["reportId"] = serde_json::json!(id);
        body["submittedAt"] = serde_json::json!(submitted);
        body["reporter"]["uuid"] = serde_json::json!(reporter);
        body["reported"]["uuid"] = serde_json::json!(reported);
        let response = app.post_json("/api/reports", &service, body).await;
        assert!(
            response.status().is_success(),
            "{}",
            response.text().await.unwrap_or_default()
        );
    }

    let history = app
        .get_json(
            &format!("/api/admin/reports/{REPORT_ID}/history"),
            &admin.access_token,
        )
        .await;
    assert!(
        history.status().is_success(),
        "{}",
        history.text().await.unwrap_or_default()
    );
    let history = history.json::<Value>().await.expect("history JSON");

    // Site resolution fails for both sides and LibertyBans fails only for reported;
    // neither fault may erase the independent report history or the other side.
    for role in ["reporter", "reported"] {
        assert_eq!(history[role]["site"]["status"], "unavailable");
        assert_eq!(history[role]["reports"]["status"], "ok");
        assert!(history[role]["reports"]["message"].is_null());
        assert_eq!(
            history[role]["reports"]["items"]
                .as_array()
                .expect("independent report history")
                .len(),
            1
        );
    }
    assert_eq!(
        history["reporter"]["reports"]["items"][0]["id"],
        "cccccccc-cccc-4ccc-8ccc-cccccccccccc"
    );
    assert_eq!(
        history["reported"]["reports"]["items"][0]["id"],
        "dddddddd-dddd-4ddd-8ddd-dddddddddddd"
    );
    assert_eq!(history["reporter"]["libertybans"]["status"], "ok");
    assert_eq!(history["reported"]["libertybans"]["status"], "unavailable");
    assert!(
        history["reported"]["libertybans"]["message"]
            .as_str()
            .is_some()
    );
}
