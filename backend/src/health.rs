//! `GET /api/health` — confirms the backend can reach MongoDB and MinIO.

use axum::{Json, extract::State, http::StatusCode};
use mongodb::bson::doc;
use serde_json::{Value, json};

use crate::AppState;

pub async fn health(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let (mongo, storage) = tokio::join!(
        state.db.run_command(doc! { "ping": 1 }),
        state.s3.head_bucket().bucket(&state.bucket).send(),
    );
    let mongodb = if mongo.is_ok() { "ok" } else { "error" };
    let storage = if storage.is_ok() { "ok" } else { "error" };
    let healthy = mongodb == "ok" && storage == "ok";

    let status = if healthy {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let body = json!({
        "status": if healthy { "ok" } else { "error" },
        "mongodb": mongodb,
        "storage": storage,
    });
    (status, Json(body))
}
