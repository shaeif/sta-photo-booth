//! Public, read-only download API used by page 3 (open to everyone via Caddy):
//! `GET /public/sessions/{uuid}` and `GET /public/sessions/{uuid}/files/{name}`.
//!
//! Only `ready` sessions are visible; anything else is the same 404 as an
//! unknown session (the `pending` view is ticket 06).

use axum::{
    Json,
    extract::{Path, State},
};
use mongodb::bson::Document;
use serde::Serialize;

use crate::{
    AppState,
    sessions::{self, ApiError},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicFile {
    name: String,
    content_type: String,
    size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicSession {
    full_name: String,
    status: &'static str,
    files: Vec<PublicFile>,
}

/// `GET /public/sessions/{uuid}`
pub async fn session(
    State(state): State<AppState>,
    Path(raw_uuid): Path<String>,
) -> Result<Json<PublicSession>, ApiError> {
    let session = find_ready(&state, &raw_uuid).await?;
    Ok(Json(PublicSession {
        full_name: session.get_str("fullName").unwrap_or_default().to_string(),
        status: "ready",
        files: files(&session),
    }))
}

/// Looks up a session that the public may see; everything else is "unknown".
async fn find_ready(state: &AppState, raw_uuid: &str) -> Result<Document, ApiError> {
    let session = sessions::find(state, raw_uuid).await?;
    if session.get_str("status") != Ok("ready") {
        return Err(ApiError::NotFound(sessions::UNKNOWN_SESSION));
    }
    Ok(session)
}

fn files(session: &Document) -> Vec<PublicFile> {
    session
        .get_array("files")
        .map(|files| {
            files
                .iter()
                .filter_map(|f| f.as_document())
                .map(|f| PublicFile {
                    name: f.get_str("name").unwrap_or_default().to_string(),
                    content_type: f.get_str("contentType").unwrap_or_default().to_string(),
                    size: f
                        .get_i64("size")
                        .or_else(|_| f.get_i32("size").map(i64::from))
                        .unwrap_or_default() as u64,
                })
                .collect()
        })
        .unwrap_or_default()
}
