//! Kiosk session API: `POST /api/kiosk/sessions` registers a new `pending`
//! session; `GET /api/kiosk/sessions/{uuid}` reports its status;
//! `POST /api/kiosk/sessions/{uuid}/cancel` is the operator's cancel.

use axum::{
    Json,
    extract::{Path, State, rejection::JsonRejection},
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

pub(crate) fn collection(state: &AppState) -> mongodb::Collection<Document> {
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
    NotFound(&'static str),
    BadRequest(&'static str),
    Conflict(&'static str),
    TooLarge(&'static str),
    Internal,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            ApiError::NotFound(m) => (StatusCode::NOT_FOUND, m),
            ApiError::Conflict(m) => (StatusCode::CONFLICT, m),
            ApiError::TooLarge(m) => (StatusCode::PAYLOAD_TOO_LARGE, m),
            ApiError::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// Parses a hyphenated UUID v4 and returns it in canonical lower-case form.
pub(crate) fn parse_uuid_v4(raw: &str) -> Option<String> {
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

#[derive(Serialize)]
pub struct SessionStatus {
    uuid: String,
    status: String,
}

/// `GET /api/kiosk/sessions/{uuid}` — the kiosk polls this while waiting.
pub async fn status(
    State(state): State<AppState>,
    Path(raw_uuid): Path<String>,
) -> Result<Json<SessionStatus>, ApiError> {
    let session = find(&state, &raw_uuid).await?;
    Ok(Json(SessionStatus {
        uuid: session.get_str("uuid").unwrap_or_default().to_string(),
        status: session.get_str("status").unwrap_or_default().to_string(),
    }))
}

/// Looks a session up by its UUID; malformed UUIDs are simply unknown sessions.
pub(crate) async fn find(state: &AppState, raw_uuid: &str) -> Result<Document, ApiError> {
    let uuid = parse_uuid_v4(raw_uuid).ok_or(ApiError::NotFound(UNKNOWN_SESSION))?;
    collection(state)
        .find_one(doc! { "uuid": &uuid })
        .await
        .map_err(|e| {
            tracing::error!("failed to look up session {uuid}: {e}");
            ApiError::Internal
        })?
        .ok_or(ApiError::NotFound(UNKNOWN_SESSION))
}

pub(crate) const UNKNOWN_SESSION: &str = "unknown session";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelledSession {
    uuid: String,
    status: &'static str,
    cancelled_at: String,
}

/// `POST /api/kiosk/sessions/{uuid}/cancel` — the operator gives up on a
/// session. Only `pending` sessions can be cancelled; `ready` and `cancelled`
/// are terminal. TouchDesigner is not told: its late upload simply gets a 409.
pub async fn cancel(
    State(state): State<AppState>,
    Path(raw_uuid): Path<String>,
) -> Result<Json<CancelledSession>, ApiError> {
    let uuid = find(&state, &raw_uuid)
        .await?
        .get_str("uuid")
        .map_err(|_| ApiError::Internal)?
        .to_string();
    let cancelled_at = DateTime::now();
    // Conditional on `pending`, so it can't race an upload that has just
    // marked the session ready (that upload's own update is conditional too).
    let result = collection(&state)
        .update_one(
            doc! { "uuid": &uuid, "status": "pending" },
            doc! { "$set": { "status": "cancelled", "cancelledAt": cancelled_at } },
        )
        .await
        .map_err(|e| {
            tracing::error!("failed to cancel session {uuid}: {e}");
            ApiError::Internal
        })?;
    if result.matched_count == 0 {
        return Err(ApiError::Conflict("session is not pending"));
    }
    Ok(Json(CancelledSession {
        uuid,
        status: "cancelled",
        cancelled_at: cancelled_at
            .try_to_rfc3339_string()
            .map_err(|_| ApiError::Internal)?,
    }))
}

fn is_duplicate_key(e: &mongodb::error::Error) -> bool {
    matches!(
        e.kind.as_ref(),
        ErrorKind::Write(WriteFailure::WriteError(w)) if w.code == DUPLICATE_KEY
    )
}
