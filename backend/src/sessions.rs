//! Kiosk session API: `POST /api/kiosk/sessions` registers a new `pending` session.

use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use mongodb::{
    IndexModel,
    bson::{DateTime, Document, doc},
    error::{ErrorKind, WriteFailure},
    options::IndexOptions,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{AppState, full_name};

pub const COLLECTION: &str = "sessions";

/// Mongo's duplicate-key error code.
const DUPLICATE_KEY: i32 = 11000;

fn collection(state: &AppState) -> mongodb::Collection<Document> {
    state.db.collection(COLLECTION)
}

/// Creates the unique index on `uuid` (idempotent; run at startup).
pub async fn ensure_indexes(db: &mongodb::Database) -> anyhow::Result<()> {
    db.collection::<Document>(COLLECTION)
        .create_index(
            IndexModel::builder()
                .keys(doc! { "uuid": 1 })
                .options(IndexOptions::builder().unique(true).build())
                .build(),
        )
        .await?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterSession {
    uuid: String,
    full_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    uuid: String,
    full_name: String,
    status: &'static str,
}

pub enum ApiError {
    BadRequest(&'static str),
    Conflict(&'static str),
    Internal,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            ApiError::Conflict(m) => (StatusCode::CONFLICT, m),
            ApiError::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// Parses a hyphenated UUID v4 and returns it in canonical lower-case form.
fn parse_uuid_v4(raw: &str) -> Option<String> {
    let is_hyphenated = raw.len() == 36;
    match Uuid::try_parse(raw) {
        Ok(uuid) if is_hyphenated && uuid.get_version_num() == 4 => {
            Some(uuid.hyphenated().to_string())
        }
        _ => None,
    }
}

pub async fn register(
    State(state): State<AppState>,
    body: Result<Json<RegisterSession>, JsonRejection>,
) -> Result<(StatusCode, Json<SessionView>), ApiError> {
    let Json(req) = body.map_err(|_| ApiError::BadRequest("expected {uuid, fullName}"))?;
    let uuid = parse_uuid_v4(&req.uuid).ok_or(ApiError::BadRequest("invalid uuid"))?;
    let full_name =
        full_name::parse(&req.full_name).ok_or(ApiError::BadRequest("invalid fullName"))?;

    let inserted = collection(&state)
        .insert_one(doc! {
            "uuid": &uuid,
            "fullName": &full_name,
            "status": "pending",
            "files": [],
            "createdAt": DateTime::now(),
        })
        .await;
    match inserted {
        Ok(_) => {}
        Err(e) if is_duplicate_key(&e) => {
            return Err(ApiError::Conflict("session already exists"));
        }
        Err(e) => {
            tracing::error!("failed to register session: {e}");
            return Err(ApiError::Internal);
        }
    }

    Ok((
        StatusCode::CREATED,
        Json(SessionView {
            uuid,
            full_name,
            status: "pending",
        }),
    ))
}

fn is_duplicate_key(e: &mongodb::error::Error) -> bool {
    matches!(
        e.kind.as_ref(),
        ErrorKind::Write(WriteFailure::WriteError(w)) if w.code == DUPLICATE_KEY
    )
}
