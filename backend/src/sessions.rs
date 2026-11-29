//! Kiosk session API: `POST /api/kiosk/sessions` registers a new `pending`
//! session; `GET /api/kiosk/sessions/{uuid}` reports its status;
//! `POST /api/kiosk/sessions/{uuid}/cancel` is the operator's cancel.
//!
//! Also the session model shared by the other modules: [`Session`],
//! [`SessionStatus`] and [`StoredFile`], as stored in the `sessions` collection.

use axum::{
    Json,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
};
use mongodb::{
    IndexModel,
    bson::{DateTime, Document, doc},
    error::{ErrorKind, WriteFailure},
    options::IndexOptions,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AppState, error::ApiError, full_name, retention};

pub const COLLECTION: &str = "sessions";

/// Mongo's duplicate-key error code.
const DUPLICATE_KEY: i32 = 11000;

/// Where a session is in its life: `pending` until TouchDesigner's upload
/// makes it `ready`, or until the operator makes it `cancelled`. Both of
/// those are terminal.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Pending,
    Ready,
    Cancelled,
}

impl SessionStatus {
    /// The value stored in (and matched against) the `status` field.
    pub fn as_str(self) -> &'static str {
        match self {
            SessionStatus::Pending => "pending",
            SessionStatus::Ready => "ready",
            SessionStatus::Cancelled => "cancelled",
        }
    }
}

/// A session document as read back from MongoDB (other fields are ignored).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub uuid: String,
    pub full_name: String,
    pub status: SessionStatus,
    #[serde(default)]
    pub files: Vec<StoredFile>,
    /// When MongoDB deletes this session (see `retention`).
    pub expires_at: DateTime,
}

/// One uploaded file, as recorded in the session's `files` and as shown in API
/// responses. The object lives at [`file_names::object_key`]`(uuid, name)`.
///
/// [`file_names::object_key`]: crate::file_names::object_key
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct StoredFile {
    pub name: String,
    pub content_type: String,
    pub size: u64,
}

pub(crate) fn collection(state: &AppState) -> mongodb::Collection<Session> {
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
    status: SessionStatus,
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

    let now = DateTime::now();
    let inserted = collection(&state)
        .clone_with_type::<Document>()
        .insert_one(doc! {
            "uuid": &uuid,
            "fullName": &full_name,
            "status": SessionStatus::Pending.as_str(),
            "files": [],
            "createdAt": now,
            "expiresAt": retention::expires_at(now, state.retention_hours),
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
            status: SessionStatus::Pending,
        }),
    ))
}

#[derive(Serialize)]
pub struct StatusView {
    uuid: String,
    status: SessionStatus,
}

/// `GET /api/kiosk/sessions/{uuid}` — the kiosk polls this while waiting.
pub async fn status(
    State(state): State<AppState>,
    Path(raw_uuid): Path<String>,
) -> Result<Json<StatusView>, ApiError> {
    let session = find(&state, &raw_uuid).await?;
    Ok(Json(StatusView {
        uuid: session.uuid,
        status: session.status,
    }))
}

/// Looks a session up by its UUID; malformed UUIDs are simply unknown sessions.
pub(crate) async fn find(state: &AppState, raw_uuid: &str) -> Result<Session, ApiError> {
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
    status: SessionStatus,
    cancelled_at: String,
}

/// `POST /api/kiosk/sessions/{uuid}/cancel` — the operator gives up on a
/// session. Only `pending` sessions can be cancelled; `ready` and `cancelled`
/// are terminal. TouchDesigner is not told: its late upload simply gets a 409.
pub async fn cancel(
    State(state): State<AppState>,
    Path(raw_uuid): Path<String>,
) -> Result<Json<CancelledSession>, ApiError> {
    let uuid = find(&state, &raw_uuid).await?.uuid;
    let cancelled_at = DateTime::now();
    // Conditional on `pending`, so it can't race an upload that has just
    // marked the session ready (that upload's own update is conditional too).
    let result = collection(&state)
        .update_one(
            doc! { "uuid": &uuid, "status": SessionStatus::Pending.as_str() },
            doc! { "$set": {
                "status": SessionStatus::Cancelled.as_str(),
                "cancelledAt": cancelled_at,
            } },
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
        status: SessionStatus::Cancelled,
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
