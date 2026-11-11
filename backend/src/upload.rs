//! TouchDesigner's upload: `POST /sessions/{uuid}/files`.
//!
//! One `multipart/form-data` request carries a `fullName` field and every file
//! for the session. Each file part is streamed straight into MinIO (see
//! [`storage::put_streamed`]); the session becomes `ready` only once the whole
//! request has been stored.
//!
//! An upload is all or nothing: if it fails for any reason (over the
//! `MAX_SESSION_FILES`/`MAX_SESSION_BYTES` limits, malformed body, client
//! disconnect, storage error), every object it stored is deleted again and the
//! session stays `pending`, so TouchDesigner can simply resend everything.

use axum::{
    Json,
    extract::{
        Multipart, Path, State,
        multipart::{Field, MultipartError, MultipartRejection},
    },
};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use mongodb::bson::{DateTime, doc};
use serde::Serialize;

use crate::{
    AppState,
    sessions::{self, ApiError},
    storage,
};

const DEFAULT_CONTENT_TYPE: &str = "application/octet-stream";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StoredFile {
    name: String,
    content_type: String,
    size: u64,
}

#[derive(Serialize)]
pub struct UploadResult {
    uuid: String,
    status: &'static str,
    files: Vec<StoredFile>,
}

pub async fn upload(
    State(state): State<AppState>,
    Path(raw_uuid): Path<String>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Json<UploadResult>, ApiError> {
    let session = sessions::find(&state, &raw_uuid).await?;
    let uuid = session.get_str("uuid").map_err(|_| ApiError::Internal)?.to_string();
    if session.get_str("status") != Ok("pending") {
        return Err(not_pending());
    }
    let multipart = multipart.map_err(|_| ApiError::BadRequest("expected multipart/form-data"))?;

    let mut keys = Vec::new();
    let result = store_and_mark_ready(&state, &uuid, multipart, &mut keys).await;
    if result.is_err() {
        storage::delete_all(&state.s3, &state.bucket, &keys).await;
    }
    result.map(|files| {
        Json(UploadResult {
            uuid,
            status: "ready",
            files,
        })
    })
}

/// Stores every file part and marks the session ready. Each object key is
/// pushed to `keys` before it is written, so the caller can clean up on error.
async fn store_and_mark_ready(
    state: &AppState,
    uuid: &str,
    mut multipart: Multipart,
    keys: &mut Vec<String>,
) -> Result<Vec<StoredFile>, ApiError> {
    let mut files = Vec::new();
    let mut total: u64 = 0;
    while let Some(field) = multipart.next_field().await.map_err(malformed)? {
        // Parts without a file name are form fields (`fullName`); the session's
        // registered name is authoritative, so they are read and ignored.
        let Some(name) = field.file_name().map(str::to_string) else {
            field.text().await.map_err(malformed)?;
            continue;
        };
        if files.len() >= state.max_session_files as usize {
            return Err(ApiError::TooLarge("too many files"));
        }
        let content_type = field
            .content_type()
            .unwrap_or(DEFAULT_CONTENT_TYPE)
            .to_string();
        let key = format!("{uuid}/{name}");
        keys.push(key.clone());
        let budget = state.max_session_bytes - total;
        let size = storage::put_streamed(
            &state.s3,
            &state.bucket,
            &key,
            &content_type,
            within_budget(field, budget),
        )
        .await
        .map_err(|e| match e.chain().find_map(|c| c.downcast_ref::<PartError>()) {
            Some(PartError::OverLimit) => ApiError::TooLarge("upload too large"),
            Some(PartError::Multipart(_)) => ApiError::BadRequest("malformed multipart body"),
            None => {
                tracing::error!("failed to store {key}: {e:#}");
                ApiError::Internal
            }
        })?;
        total += size;
        files.push(StoredFile {
            name,
            content_type,
            size,
        });
    }
    if files.is_empty() {
        return Err(ApiError::BadRequest("no files in upload"));
    }

    let stored: Vec<_> = files
        .iter()
        .map(|f| doc! { "name": &f.name, "contentType": &f.content_type, "size": f.size as i64 })
        .collect();
    // Conditional on `pending`, so a session cancelled mid-upload never becomes ready.
    let updated = sessions::collection(state)
        .update_one(
            doc! { "uuid": uuid, "status": "pending" },
            doc! { "$set": { "status": "ready", "readyAt": DateTime::now(), "files": stored } },
        )
        .await
        .map_err(|e| {
            tracing::error!("failed to mark session {uuid} ready: {e}");
            ApiError::Internal
        })?;
    if updated.matched_count == 0 {
        return Err(not_pending());
    }
    Ok(files)
}

/// Why reading one file part failed.
#[derive(Debug)]
enum PartError {
    Multipart(MultipartError),
    /// The session's remaining `MAX_SESSION_BYTES` budget was exceeded.
    OverLimit,
}

impl std::fmt::Display for PartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PartError::Multipart(e) => write!(f, "reading multipart body: {e}"),
            PartError::OverLimit => f.write_str("upload exceeds MAX_SESSION_BYTES"),
        }
    }
}

impl std::error::Error for PartError {}

/// Passes `field`'s chunks through until more than `budget` bytes have been
/// seen, then fails — so an oversized upload stops as soon as it crosses the
/// limit, without reading (or storing) the rest.
fn within_budget(
    field: Field<'_>,
    budget: u64,
) -> impl Stream<Item = Result<Bytes, PartError>> + '_ {
    field.scan(budget, |remaining, chunk| {
        let item = match chunk {
            Err(e) => Err(PartError::Multipart(e)),
            Ok(bytes) if bytes.len() as u64 > *remaining => Err(PartError::OverLimit),
            Ok(bytes) => {
                *remaining -= bytes.len() as u64;
                Ok(bytes)
            }
        };
        std::future::ready(Some(item))
    })
}

fn not_pending() -> ApiError {
    ApiError::Conflict("session is not awaiting files")
}

fn malformed(_: MultipartError) -> ApiError {
    ApiError::BadRequest("malformed multipart body")
}
