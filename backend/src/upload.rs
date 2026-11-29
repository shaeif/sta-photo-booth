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

use std::{
    collections::HashMap,
    sync::{Arc, Mutex as StdMutex},
};

use axum::{
    Json,
    extract::{
        Multipart, Path, State,
        multipart::{Field, MultipartError, MultipartRejection},
    },
};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use mongodb::bson::{self, DateTime, doc};
use serde::Serialize;
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::{
    AppState,
    error::ApiError,
    file_names::{self, UniqueNames},
    retention,
    sessions::{self, SessionStatus, StoredFile},
    storage,
};

const DEFAULT_CONTENT_TYPE: &str = "application/octet-stream";

#[derive(Serialize)]
pub struct UploadResult {
    uuid: String,
    status: SessionStatus,
    files: Vec<StoredFile>,
}

pub async fn upload(
    State(state): State<AppState>,
    Path(raw_uuid): Path<String>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Json<UploadResult>, ApiError> {
    let session = sessions::find(&state, &raw_uuid).await?;
    if session.status != SessionStatus::Pending {
        return Err(not_pending());
    }
    let uuid = session.uuid;
    let multipart = multipart.map_err(|_| ApiError::BadRequest("expected multipart/form-data"))?;

    // Run in its own task so the cleanup below also happens if hyper drops
    // this handler (e.g. the connection goes away).
    let files = tokio::spawn(store_or_clean_up(state, uuid.clone(), multipart))
        .await
        .map_err(|e| {
            tracing::error!("upload task for {uuid} failed: {e}");
            ApiError::Internal
        })??;
    Ok(Json(UploadResult {
        uuid,
        status: SessionStatus::Ready,
        files,
    }))
}

/// One upload at a time per session: a retry waits until a failed attempt has
/// finished deleting its objects (which have the same keys as the retry's).
///
/// The session is checked to be `pending` again once the lock is held, before
/// anything is written: an attempt that queued behind one which then
/// succeeded must not overwrite (or, on its 409, delete) the ready session's
/// objects. Only the lock holder can make a session `ready`, so an attempt
/// that saw `pending` under the lock never touches a ready session's files.
async fn store_or_clean_up(
    state: AppState,
    uuid: String,
    multipart: Multipart,
) -> Result<Vec<StoredFile>, ApiError> {
    let _lock = state.upload_locks.lock(&uuid).await;
    if sessions::find(&state, &uuid).await?.status != SessionStatus::Pending {
        return Err(not_pending());
    }
    let mut keys = Vec::new();
    let result = store_and_mark_ready(&state, &uuid, multipart, &mut keys).await;
    if result.is_err() {
        storage::delete_all(&state.s3, &state.bucket, &keys).await;
    }
    result
}

/// Per-session upload locks; entries are removed when nobody holds or awaits them.
#[derive(Default)]
pub(crate) struct UploadLocks(StdMutex<HashMap<String, Arc<Mutex<()>>>>);

impl UploadLocks {
    async fn lock(&self, uuid: &str) -> UploadLock<'_> {
        let mutex = self
            .0
            .lock()
            .unwrap()
            .entry(uuid.to_string())
            .or_default()
            .clone();
        UploadLock {
            locks: self,
            uuid: uuid.to_string(),
            guard: Some(mutex.lock_owned().await),
        }
    }
}

struct UploadLock<'a> {
    locks: &'a UploadLocks,
    uuid: String,
    guard: Option<OwnedMutexGuard<()>>,
}

impl Drop for UploadLock<'_> {
    fn drop(&mut self) {
        let mut map = self.locks.0.lock().unwrap();
        self.guard = None;
        if map
            .get(&self.uuid)
            .is_some_and(|m| Arc::strong_count(m) == 1)
        {
            map.remove(&self.uuid);
        }
    }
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
    let mut names = UniqueNames::default();
    while let Some(field) = multipart.next_field().await.map_err(malformed)? {
        // Parts without a file name are form fields (`fullName`); the session's
        // registered name is authoritative, so they are read and ignored.
        let Some(original) = field.file_name().map(file_names::sanitise) else {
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
        let name = names.claim(original);
        let key = file_names::object_key(uuid, &name);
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
        .map_err(
            |e| match e.chain().find_map(|c| c.downcast_ref::<PartError>()) {
                Some(PartError::OverLimit) => ApiError::TooLarge("upload too large"),
                Some(PartError::Multipart(e)) => malformed(e),
                None => {
                    tracing::error!("failed to store {key}: {e:#}");
                    ApiError::Internal
                }
            },
        )?;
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

    let stored = bson::to_bson(&files).map_err(|e| {
        tracing::error!("failed to encode files of session {uuid}: {e}");
        ApiError::Internal
    })?;
    // Conditional on `pending`, so a session cancelled mid-upload never becomes ready.
    let ready_at = DateTime::now();
    let updated = sessions::collection(state)
        .update_one(
            doc! { "uuid": uuid, "status": SessionStatus::Pending.as_str() },
            doc! { "$set": {
                "status": SessionStatus::Ready.as_str(),
                "readyAt": ready_at,
                // Visitor data is kept RETENTION_HOURS from the upload.
                "expiresAt": retention::expires_at(ready_at, state.retention_hours),
                "files": stored,
            } },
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

fn malformed(_: impl std::error::Error) -> ApiError {
    ApiError::BadRequest("malformed multipart body")
}
