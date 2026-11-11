//! TouchDesigner's upload: `POST /sessions/{uuid}/files`.
//!
//! One `multipart/form-data` request carries a `fullName` field and every file
//! for the session. Each file part is streamed straight into MinIO (see
//! [`storage::put_streamed`]); the session becomes `ready` only once the whole
//! request has been stored.
//!
//! Size/count limits and cleanup of partially stored files on failure are not
//! enforced here yet (ticket 08); the per-part loop below is where they go.

use axum::{
    Json,
    extract::{
        Multipart, Path, State,
        multipart::{MultipartError, MultipartRejection},
    },
};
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
    let uuid = session
        .get_str("uuid")
        .map_err(|_| ApiError::Internal)?
        .to_string();
    if session.get_str("status") != Ok("pending") {
        return Err(not_pending());
    }
    let mut multipart =
        multipart.map_err(|_| ApiError::BadRequest("expected multipart/form-data"))?;

    let mut files = Vec::new();
    while let Some(field) = multipart.next_field().await.map_err(malformed)? {
        // Parts without a file name are form fields (`fullName`); the session's
        // registered name is authoritative, so they are read and ignored.
        let Some(name) = field.file_name().map(str::to_string) else {
            field.text().await.map_err(malformed)?;
            continue;
        };
        let content_type = field
            .content_type()
            .unwrap_or(DEFAULT_CONTENT_TYPE)
            .to_string();
        let key = format!("{uuid}/{name}");
        let size = storage::put_streamed(&state.s3, &state.bucket, &key, &content_type, field)
            .await
            .map_err(|e| {
                if e.chain().any(|c| c.is::<MultipartError>()) {
                    ApiError::BadRequest("malformed multipart body")
                } else {
                    tracing::error!("failed to store {key}: {e:#}");
                    ApiError::Internal
                }
            })?;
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
    let updated = sessions::collection(&state)
        .update_one(
            doc! { "uuid": &uuid, "status": "pending" },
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

    Ok(Json(UploadResult {
        uuid,
        status: "ready",
        files,
    }))
}

fn not_pending() -> ApiError {
    ApiError::Conflict("session is not awaiting files")
}

fn malformed(_: MultipartError) -> ApiError {
    ApiError::BadRequest("malformed multipart body")
}
