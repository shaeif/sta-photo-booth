pub mod config;
mod error;
mod file_names;
mod full_name;
mod health;
mod public;
mod retention;
mod sessions;
mod storage;
mod upload;

use anyhow::Result;
use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, post},
};

use config::Config;

/// Shared handles available to every request handler.
#[derive(Clone)]
pub(crate) struct AppState {
    pub db: mongodb::Database,
    pub s3: aws_sdk_s3::Client,
    pub bucket: String,
    pub max_session_bytes: u64,
    pub max_session_files: u32,
    pub retention_hours: u32,
    pub upload_locks: std::sync::Arc<upload::UploadLocks>,
}

/// Connects to MongoDB and MinIO, ensures the bucket, indexes and retention
/// expiry (TTL index + lifecycle rule) are set up, and returns the router.
pub async fn build_app(config: Config) -> Result<Router> {
    let mongo = mongodb::Client::with_uri_str(&config.mongo_uri).await?;
    let db = mongo.database(&config.mongo_db);
    sessions::ensure_indexes(&db).await?;

    let s3 = storage::client(&config);
    storage::ensure_bucket(&s3, &config.s3_bucket).await?;
    retention::ensure(&db, &s3, &config.s3_bucket, config.retention_hours).await?;

    let state = AppState {
        db,
        s3,
        bucket: config.s3_bucket.clone(),
        max_session_bytes: config.max_session_bytes,
        max_session_files: config.max_session_files,
        retention_hours: config.retention_hours,
        upload_locks: Default::default(),
    };

    Ok(Router::new()
        .route("/api/health", get(health::health))
        .route("/api/kiosk/sessions", post(sessions::register))
        .route("/api/kiosk/sessions/{uuid}", get(sessions::status))
        .route("/api/kiosk/sessions/{uuid}/cancel", post(sessions::cancel))
        // Page 3 (download page): read-only, open to everyone via Caddy.
        .route("/public/sessions/{uuid}", get(public::session))
        .route("/public/sessions/{uuid}/files/{name}", get(public::file))
        // TouchDesigner's upload, on the backend's VPN address (never via Caddy).
        // Bodies are streamed, so axum's 2 MB default body limit is lifted here;
        // MAX_SESSION_BYTES / MAX_SESSION_FILES are enforced while streaming.
        .route(
            "/sessions/{uuid}/files",
            post(upload::upload).layer(DefaultBodyLimit::disable()),
        )
        .with_state(state))
}
