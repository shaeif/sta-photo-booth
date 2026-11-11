pub mod config;
mod full_name;
mod health;
mod sessions;
mod storage;

use anyhow::Result;
use axum::{
    Router,
    routing::{get, post},
};

use config::Config;

/// Shared handles available to every request handler.
#[derive(Clone)]
pub(crate) struct AppState {
    pub db: mongodb::Database,
    pub s3: aws_sdk_s3::Client,
    pub bucket: String,
}

/// Connects to MongoDB and MinIO, ensures the bucket exists, and returns the router.
pub async fn build_app(config: Config) -> Result<Router> {
    let mongo = mongodb::Client::with_uri_str(&config.mongo_uri).await?;
    let db = mongo.database(&config.mongo_db);
    sessions::ensure_indexes(&db).await?;

    let s3 = storage::client(&config);
    storage::ensure_bucket(&s3, &config.s3_bucket).await?;

    let state = AppState {
        db,
        s3,
        bucket: config.s3_bucket.clone(),
    };

    Ok(Router::new()
        .route("/api/health", get(health::health))
        .route("/api/kiosk/sessions", post(sessions::register))
        .with_state(state))
}
