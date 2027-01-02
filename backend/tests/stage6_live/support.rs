#![allow(dead_code)]

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use auth::app::bootstrap::build_s3_client;
use auth::app::config::{
    AppConfig, DatabaseConfig, DiscordConfig, EmailConfig, EmailProviderKind, LittlemiceConfig,
    MetricsConfig, ReceiptProviderKind, ReceiptsConfig, S3Config, ShopConfig,
    ShopPaymentProviderKind,
};
use auth::app::router::build_router;
use auth::app::state::{AppState, SharedAppState};
use auth::services::db::{connect_db, run_migrations};
use auth::services::libertybans::LibertyBansHistoryProvider;
use auth::services::ownership::catalog::ensure_system_assets;
use aws_sdk_s3::primitives::ByteStream;
use sea_orm::DatabaseConnection;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::RwLock;

pub struct LiveApp {
    pub address: String,
    pub client: reqwest::Client,
    pub db: DatabaseConnection,
    pub config: AppConfig,
    pub s3: aws_sdk_s3::Client,
    pub drop_next_upload_response: Arc<AtomicBool>,
    _server_task: tokio::task::JoinHandle<()>,
    _expiry_worker: Option<tokio::task::JoinHandle<()>>,
}

#[derive(Clone)]
pub struct IssuedUser {
    pub user_id: String,
    pub access_token: String,
}

impl Drop for LiveApp {
    fn drop(&mut self) {
        self._server_task.abort();
        if let Some(worker) = &self._expiry_worker {
            worker.abort();
        }
    }
}

impl LiveApp {
    pub async fn spawn(provider: Option<Arc<dyn LibertyBansHistoryProvider>>) -> Self {
        Self::spawn_internal(provider, None, None).await
    }

    pub async fn spawn_with_recovery_options(
        provider: Option<Arc<dyn LibertyBansHistoryProvider>>,
        database_url: String,
        push_ttl_seconds: i64,
        expiry_check_interval_seconds: u64,
    ) -> Self {
        Self::spawn_internal(
            provider,
            Some(database_url),
            Some((push_ttl_seconds, expiry_check_interval_seconds)),
        )
        .await
    }

    async fn spawn_internal(
        provider: Option<Arc<dyn LibertyBansHistoryProvider>>,
        database_url: Option<String>,
        timing: Option<(i64, u64)>,
    ) -> Self {
        let mut config = live_config();
        if let Some(database_url) = database_url {
            assert!(
                database_url.starts_with("postgres://")
                    || database_url.starts_with("postgresql://"),
                "recovery database URL must be PostgreSQL"
            );
            assert!(
                database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"),
                "refusing non-loopback recovery database URL"
            );
            config.database.db_url = database_url;
        }
        if let Some((push_ttl_seconds, expiry_check_interval_seconds)) = timing {
            assert!(push_ttl_seconds > 0 && expiry_check_interval_seconds > 0);
            config.littlemice.push_ttl_seconds = push_ttl_seconds;
            config.littlemice.expiry_check_interval_seconds = expiry_check_interval_seconds;
        }
        let db = connect_db(&config.database)
            .await
            .expect("connect isolated stage-6 PostgreSQL");
        for attempt in 1..=2 {
            run_migrations(&db)
                .await
                .unwrap_or_else(|error| panic!("stage-6 migration attempt {attempt}: {error}"));
            ensure_system_assets(&db)
                .await
                .unwrap_or_else(|error| panic!("stage-6 asset attempt {attempt}: {error}"));
        }
        let s3 = build_s3_client(&config.s3)
            .await
            .expect("build production S3 client");
        s3.head_bucket()
            .bucket(&config.s3.bucket)
            .send()
            .await
            .expect("pre-created isolated bucket must be accessible; refusing auto-create");
        Self::spawn_with_components(config, db, s3, provider, timing.is_some()).await
    }

    async fn spawn_with_components(
        mut config: AppConfig,
        db: DatabaseConnection,
        s3: aws_sdk_s3::Client,
        provider: Option<Arc<dyn LibertyBansHistoryProvider>>,
        start_expiry_worker: bool,
    ) -> Self {
        let bind_address =
            std::env::var("SVO_STAGE6_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:0".to_string());
        assert!(
            bind_address.starts_with("127.0.0.1:") || bind_address.starts_with("localhost:"),
            "refusing non-loopback stage-6 bind address"
        );
        let listener = TcpListener::bind(&bind_address)
            .await
            .expect("bind stage-6 loopback port");
        let address = format!("http://{}", listener.local_addr().expect("local address"));
        config.binding_address = listener.local_addr().expect("local address").to_string();
        config.metrics.public_base_url = address.clone();
        config.littlemice.public_base_url = address.clone();
        let app_state = AppState::new(config.clone(), db.clone(), s3.clone());
        let app_state = match provider {
            Some(provider) => app_state.with_libertybans_provider(provider),
            None => app_state,
        };
        let state: SharedAppState = Arc::new(RwLock::new(app_state));
        let expiry_worker = start_expiry_worker
            .then(|| auth::app::bootstrap::spawn_littlemice_expiry_worker(state.clone()));
        let drop_next_upload_response = Arc::new(AtomicBool::new(false));
        let app = build_router(state).layer(axum::middleware::from_fn_with_state(
            drop_next_upload_response.clone(),
            drop_upload_response_body,
        ));
        let server_task = tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, app.into_make_service()).await {
                panic!("serve stage-6 app: {error}");
            }
        });
        let app = Self {
            address,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("stage-6 HTTP client"),
            db,
            config,
            s3,
            drop_next_upload_response,
            _server_task: server_task,
            _expiry_worker: expiry_worker,
        };
        app.wait_until_ready().await;
        app
    }

    async fn wait_until_ready(&self) {
        for _ in 0..100 {
            if let Ok(response) = self.client.get(self.url("/api/health")).send().await
                && response.status().is_success()
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("stage-6 app did not become ready");
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.address, path)
    }

    pub async fn get(&self, path: &str, token: &str) -> reqwest::Response {
        self.client
            .get(self.url(path))
            .bearer_auth(token)
            .send()
            .await
            .expect("stage-6 GET")
    }

    pub async fn get_without_auth(&self, path: &str) -> reqwest::Response {
        self.client
            .get(self.url(path))
            .send()
            .await
            .expect("stage-6 anonymous GET")
    }

    pub async fn post_json(
        &self,
        path: &str,
        token: &str,
        body: serde_json::Value,
    ) -> reqwest::Response {
        self.client
            .post(self.url(path))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .expect("stage-6 POST")
    }

    pub async fn put_json(
        &self,
        path: &str,
        token: &str,
        body: serde_json::Value,
    ) -> reqwest::Response {
        self.client
            .put(self.url(path))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .expect("stage-6 PUT")
    }

    pub async fn post_without_auth(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> reqwest::Response {
        self.client
            .post(self.url(path))
            .json(&body)
            .send()
            .await
            .expect("stage-6 anonymous POST")
    }

    pub async fn issue_user_token(&self, username: &str, is_superuser: bool) -> IssuedUser {
        self.issue_user(username, None, None, is_superuser).await
    }

    pub async fn issue_user_token_with_id(
        &self,
        username: &str,
        user_id: &str,
        avatar_url: Option<&str>,
        is_superuser: bool,
    ) -> IssuedUser {
        self.issue_user(username, Some(user_id), avatar_url, is_superuser)
            .await
    }

    async fn issue_user(
        &self,
        username: &str,
        user_id: Option<&str>,
        avatar_url: Option<&str>,
        is_superuser: bool,
    ) -> IssuedUser {
        let response = self
            .post_without_auth(
                "/api/test/issue-token",
                serde_json::json!({
                    "username": username,
                    "userId": user_id,
                    "avatarUrl": avatar_url,
                    "isSuperuser": is_superuser,
                    "restrictions": [],
                }),
            )
            .await;
        assert!(
            response.status().is_success(),
            "issue token failed: {}",
            response.text().await.unwrap_or_default()
        );
        let body: serde_json::Value = response.json().await.expect("issue token JSON");
        IssuedUser {
            user_id: body["userId"].as_str().expect("userId").to_string(),
            access_token: body["accessToken"]
                .as_str()
                .expect("accessToken")
                .to_string(),
        }
    }

    pub async fn create_service_token(&self, admin: &IssuedUser, system_name: &str) -> String {
        let response = self
            .post_json(
                "/api/admin/service-tokens",
                &admin.access_token,
                serde_json::json!({
                    "systemName": system_name,
                    "description": "isolated stage-6 owner"
                }),
            )
            .await;
        assert!(
            response.status().is_success(),
            "create service token failed: {}",
            response.text().await.unwrap_or_default()
        );
        response
            .json::<serde_json::Value>()
            .await
            .expect("service token JSON")["plaintextToken"]
            .as_str()
            .expect("plaintextToken")
            .to_string()
    }

    pub async fn create_uploader(&self, admin: &IssuedUser, owner: &str) -> (String, String) {
        let response = self
            .post_json(
                "/api/admin/report-archive-uploaders",
                &admin.access_token,
                serde_json::json!({
                    "ownerSystemName": owner,
                    "description": "isolated stage-6 game uploader"
                }),
            )
            .await;
        assert!(
            response.status().is_success(),
            "create uploader failed: {}",
            response.text().await.unwrap_or_default()
        );
        uploader_secrets(response).await
    }

    pub async fn rotate_uploader(&self, admin: &IssuedUser, uploader_id: &str) -> (String, String) {
        let response = self
            .post_json(
                &format!("/api/admin/report-archive-uploaders/{uploader_id}/rotate"),
                &admin.access_token,
                serde_json::json!({"reason": "stage-6 rotation"}),
            )
            .await;
        assert!(response.status().is_success());
        uploader_secrets(response).await
    }

    pub async fn revoke_uploader(&self, admin: &IssuedUser, uploader_id: &str) {
        let response = self
            .post_json(
                &format!("/api/admin/report-archive-uploaders/{uploader_id}/revoke"),
                &admin.access_token,
                serde_json::json!({"reason": "stage-6 revoke"}),
            )
            .await;
        assert!(response.status().is_success());
    }

    pub async fn upload_zip(
        &self,
        token: &str,
        report_id: &str,
        match_id: &str,
        recording_id: &str,
        tick: i64,
        bytes: Vec<u8>,
    ) -> reqwest::Response {
        self.try_upload_zip(token, report_id, match_id, recording_id, tick, bytes)
            .await
            .expect("stage-6 ZIP upload")
    }

    pub async fn try_upload_zip(
        &self,
        token: &str,
        report_id: &str,
        match_id: &str,
        recording_id: &str,
        tick: i64,
        bytes: Vec<u8>,
    ) -> reqwest::Result<reqwest::Response> {
        let sha256 = sha256_hex(&bytes);
        self.client
            .put(self.url(&format!("/api/reports/{report_id}/archive/content")))
            .bearer_auth(token)
            .header(reqwest::header::CONTENT_TYPE, "application/zip")
            .header("X-Match-Id", match_id)
            .header("X-Recording-Id", recording_id)
            .header("X-Record-Tick", tick.to_string())
            .header("X-Archive-Sha256", sha256)
            .body(bytes)
            .send()
            .await
    }

    pub async fn object_keys(&self, prefix: &str) -> Vec<String> {
        let mut keys = Vec::new();
        let mut continuation = None;
        loop {
            let output = self
                .s3
                .list_objects_v2()
                .bucket(&self.config.s3.bucket)
                .prefix(prefix)
                .set_continuation_token(continuation)
                .send()
                .await
                .expect("list isolated objects");
            keys.extend(
                output
                    .contents()
                    .iter()
                    .filter_map(|object| object.key().map(str::to_string)),
            );
            if !output.is_truncated().unwrap_or(false) {
                break;
            }
            continuation = output.next_continuation_token().map(str::to_string);
        }
        keys.sort();
        keys
    }

    pub async fn multipart_uploads(&self, prefix: &str) -> Vec<(String, String)> {
        let mut uploads = Vec::new();
        let mut key_marker = None;
        let mut upload_id_marker = None;
        loop {
            let output = self
                .s3
                .list_multipart_uploads()
                .bucket(&self.config.s3.bucket)
                .prefix(prefix)
                .set_key_marker(key_marker)
                .set_upload_id_marker(upload_id_marker)
                .send()
                .await
                .expect("list isolated multipart uploads");
            uploads.extend(output.uploads().iter().filter_map(|upload| {
                Some((upload.key()?.to_string(), upload.upload_id()?.to_string()))
            }));
            if !output.is_truncated().unwrap_or(false) {
                break;
            }
            key_marker = output.next_key_marker().map(str::to_string);
            upload_id_marker = output.next_upload_id_marker().map(str::to_string);
        }
        uploads.sort();
        uploads
    }

    pub async fn object_bytes(&self, key: &str) -> Vec<u8> {
        self.s3
            .get_object()
            .bucket(&self.config.s3.bucket)
            .key(key)
            .send()
            .await
            .expect("get isolated object")
            .body
            .collect()
            .await
            .expect("read isolated object")
            .into_bytes()
            .to_vec()
    }

    pub async fn delete_object(&self, key: &str) {
        self.s3
            .delete_object()
            .bucket(&self.config.s3.bucket)
            .key(key)
            .send()
            .await
            .expect("delete isolated object");
    }
}

async fn drop_upload_response_body(
    axum::extract::State(flag): axum::extract::State<Arc<AtomicBool>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let should_drop = flag.load(Ordering::SeqCst)
        && request.method() == axum::http::Method::PUT
        && request.uri().path().ends_with("/archive/content");
    let response = next.run(request).await;
    if !should_drop {
        return response;
    }
    flag.store(false, Ordering::SeqCst);
    let (parts, _) = response.into_parts();
    let body = axum::body::Body::from_stream(futures_util::stream::once(async {
        Err::<axum::body::Bytes, std::io::Error>(std::io::Error::new(
            std::io::ErrorKind::ConnectionReset,
            "intentional stage-6 lost response body",
        ))
    }));
    axum::response::Response::from_parts(parts, body)
}

async fn uploader_secrets(response: reqwest::Response) -> (String, String) {
    let body: serde_json::Value = response.json().await.expect("uploader JSON");
    (
        body["id"].as_str().expect("uploader ID").to_string(),
        body["plaintextToken"]
            .as_str()
            .expect("uploader plaintext")
            .to_string(),
    )
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn make_flashback_zip(total_ticks: u64, payload: &[u8]) -> Vec<u8> {
    use std::io::{Cursor, Write};

    let metadata = format!(
        "{{\"uuid\":\"6111a869-a950-4284-b68e-5cff52119ff7\",\"version\":\"1.21.1\",\"protocol_version\":767,\"total_ticks\":{total_ticks},\"markers\":{{}},\"chunks\":{{\"c0.flashback\":{{\"duration\":{total_ticks},\"forcePlayerSnapshot\":false}}}}}}"
    );
    let mut chunk = Vec::new();
    chunk.extend_from_slice(&(-0x287F177C_i32).to_be_bytes());
    chunk.push(2);
    for id in ["flashback:action/next_tick", "flashback:action/game_packet"] {
        chunk.push(id.len() as u8);
        chunk.extend_from_slice(id.as_bytes());
    }
    chunk.extend_from_slice(&0_i32.to_be_bytes());
    chunk.push(1);
    chunk.extend_from_slice(&(payload.len() as i32).to_be_bytes());
    chunk.extend_from_slice(payload);
    for _ in 0..total_ticks {
        chunk.push(0);
        chunk.extend_from_slice(&0_i32.to_be_bytes());
    }

    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer
        .start_file("metadata.json", options)
        .expect("metadata");
    writer
        .write_all(metadata.as_bytes())
        .expect("metadata bytes");
    writer.start_file("c0.flashback", options).expect("chunk");
    writer.write_all(&chunk).expect("chunk bytes");
    writer
        .start_file("level_chunk_caches/0", options)
        .expect("cache");
    writer.write_all(b"stage6-cache").expect("cache bytes");
    writer.finish().expect("finish ZIP").into_inner()
}

pub fn required_env(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| {
        panic!("{key} is required for the opt-in stage-6 live test; use only isolated loopback resources")
    })
}

pub fn load_b6_fixture() -> Vec<u8> {
    let path = required_env("SVO_STAGE6_B6_ZIP");
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("cannot read SVO_STAGE6_B6_ZIP={path}: {error}"));
    assert_eq!(bytes.len(), 155_686, "unexpected B6 fixture size");
    assert_eq!(
        sha256_hex(&bytes),
        "68939ae1b27f481068a0797367a2b173743f0dba57f8ad32332b2e3fef33dc38",
        "unexpected B6 fixture SHA-256"
    );
    bytes
}

pub const BROWSER_PNG_FILES: [(&str, Option<(u32, u32, u32, u32)>); 9] = [
    ("s6b-b6-first.png", None),
    ("s6b-b6-marker.png", None),
    ("s6b-b6-back.png", None),
    ("s6b-b6-end.png", None),
    ("s6b-b6-natural-tail.png", None),
    ("s6b-long-final-first.png", None),
    ("s6b-long-final-5999.png", Some((0, 0, 334, 426))),
    ("s6b-long-final-6000.png", Some((335, 0, 334, 426))),
    ("s6b-long-final-end.png", None),
];

pub const BROWSER_PROOF_PNG_FILES: [(&str, Option<(u32, u32, u32, u32)>); 2] = [
    ("s6b-long-final-marker.png", None),
    ("s6b-long-final-back.png", Some((167, 107, 335, 213))),
];

pub fn load_browser_png(file_name: &str, crop: Option<(u32, u32, u32, u32)>) -> Vec<u8> {
    let root = required_env("SVO_STAGE6_SCREENSHOT_DIR");
    let path = std::path::Path::new(&root).join(file_name);
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("cannot read browser PNG {}: {error}", path.display()));
    assert_eq!(
        image::guess_format(&bytes).expect("browser PNG format"),
        image::ImageFormat::Png,
        "browser fixture is not PNG: {}",
        path.display()
    );
    let mut image = image::load_from_memory(&bytes)
        .unwrap_or_else(|error| panic!("cannot decode browser PNG {}: {error}", path.display()));
    let Some((x, y, width, height)) = crop else {
        return bytes;
    };
    let cropped = image::imageops::crop(&mut image, x, y, width, height).to_image();
    let mut output = Cursor::new(Vec::new());
    cropped
        .write_to(&mut output, image::ImageFormat::Png)
        .expect("encode cropped browser PNG");
    output.into_inner()
}

pub async fn upload_browser_png(app: &LiveApp, key: &str, bytes: Vec<u8>) {
    app.s3
        .put_object()
        .bucket(&app.config.s3.bucket)
        .key(key)
        .content_type("image/png")
        .body(ByteStream::from(bytes.clone()))
        .send()
        .await
        .expect("upload browser PNG");
    let stored = app.object_bytes(key).await;
    assert_eq!(stored, bytes, "browser PNG read-back differs for {key}");
    image::load_from_memory(&stored).expect("stored browser PNG must decode");
}

fn live_config() -> AppConfig {
    let db_url = required_env("SVO_STAGE6_DATABASE_URL");
    assert!(
        db_url.starts_with("postgres://") || db_url.starts_with("postgresql://"),
        "SVO_STAGE6_DATABASE_URL must be PostgreSQL"
    );
    assert!(
        db_url.contains("@127.0.0.1:") || db_url.contains("@localhost:"),
        "refusing non-loopback stage-6 database URL"
    );
    let endpoint = required_env("SVO_STAGE6_S3_ENDPOINT");
    assert!(
        endpoint.starts_with("http://127.0.0.1:") || endpoint.starts_with("http://localhost:"),
        "refusing non-loopback stage-6 S3 endpoint"
    );
    let jwt_secret = required_env("SVO_STAGE6_JWT_SECRET");
    assert!(jwt_secret.len() >= 32, "stage-6 JWT secret is too short");
    let database = DatabaseConfig { db_url };
    let s3 = S3Config {
        endpoint: Some(endpoint),
        region: std::env::var("SVO_STAGE6_S3_REGION").unwrap_or_else(|_| "us-east-1".to_string()),
        bucket: required_env("SVO_STAGE6_S3_BUCKET"),
        access_key_id: required_env("SVO_STAGE6_S3_ACCESS_KEY"),
        secret_access_key: required_env("SVO_STAGE6_S3_SECRET_KEY"),
        force_path_style: true,
    };
    AppConfig {
        binding_address: "127.0.0.1:0".to_string(),
        velocity_service_name: None,
        discord: DiscordConfig {
            api_base_url: "https://discord.test/api/v10".to_string(),
            oauth2_url: "https://discord.test/oauth".to_string(),
            redirect_url: "http://localhost:5173/auth/callback".to_string(),
            client_id: "stage6-test-client".to_string(),
            client_secret: "stage6-test-secret".to_string(),
            required_scopes: vec!["identify".to_string()],
            discord_proxy: None,
            bot_token: None,
            events_guild_id: None,
            http_timeout_ms: 1_000,
        },
        email: EmailConfig {
            enabled: false,
            provider: EmailProviderKind::Xyecoc,
            xyecoc: None,
            retry_interval_seconds: 300,
            failure_after_seconds: 86_400,
        },
        database,
        s3,
        metrics: MetricsConfig {
            ingest_secret: None,
            upload_max_bytes: 16 * 1024 * 1024,
            upload_timeout_seconds: 30,
            discord_channel_id: None,
            discord_retry_interval_seconds: 1,
            discord_max_attempts: 1,
            public_base_url: String::new(),
        },
        littlemice: LittlemiceConfig {
            public_base_url: String::new(),
            push_ttl_seconds: 60,
            screenshot_max_bytes: 3840 * 2160 * 4,
            log_max_bytes: 1024 * 1024,
            info_max_bytes: 1024 * 1024,
            expiry_check_interval_seconds: 5,
            cleanup_interval_seconds: 3600,
            retention_days: 30,
            discord_log_channel_id: None,
        },
        shop: ShopConfig {
            payment_provider: ShopPaymentProviderKind::Mock,
            yookassa: None,
            pending_payment_ttl_seconds: 900,
            reconciliation_interval_seconds: 30,
        },
        receipts: ReceiptsConfig {
            enabled: false,
            provider: ReceiptProviderKind::MyTax,
            retry_interval_seconds: 900,
            failure_after_seconds: 604_800,
            mytax: None,
        },
        pow_complexity: 1,
        jwt_secret,
        gamervii_compat: None,
    }
}
