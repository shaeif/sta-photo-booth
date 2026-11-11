//! Public, read-only download API used by page 3 (open to everyone via Caddy):
//! `GET /public/sessions/{uuid}` and `GET /public/sessions/{uuid}/files/{name}`.
//!
//! `ready` sessions show their name and files, `pending` ones only their
//! status; anything else is the same 404 as an unknown session (see `hidden`).

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use mongodb::bson::Document;
use serde::{Deserialize, Serialize};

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

/// Body of `GET /public/sessions/{uuid}`: `{status: "pending"}` or
/// `{status: "ready", fullName, files}`. A pending session's name and files
/// are never revealed.
#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum PublicSession {
    Pending,
    Ready {
        #[serde(rename = "fullName")]
        full_name: String,
        files: Vec<PublicFile>,
    },
}

/// `GET /public/sessions/{uuid}`
pub async fn session(
    State(state): State<AppState>,
    Path(raw_uuid): Path<String>,
) -> Result<Json<PublicSession>, ApiError> {
    Ok(Json(match find_visible(&state, &raw_uuid).await? {
        Visible::Pending => PublicSession::Pending,
        Visible::Ready(session) => PublicSession::Ready {
            full_name: session.get_str("fullName").unwrap_or_default().to_string(),
            files: files(&session),
        },
    }))
}

#[derive(Deserialize)]
pub struct FileQuery {
    download: Option<String>,
}

/// `GET /public/sessions/{uuid}/files/{name}` — streams one file from MinIO.
///
/// Supports a single HTTP byte range (`Range: bytes=…`), which iOS Safari needs
/// to play videos inline: it probes with `bytes=0-1` and refuses to play a
/// video served without 206 responses. `?download=1` adds
/// `Content-Disposition: attachment` so browsers save instead of display.
/// Every response carries `X-Content-Type-Options: nosniff`; types that could
/// run script on our origin are always attachments (see [`can_run_script`]).
pub async fn file(
    State(state): State<AppState>,
    Path((raw_uuid, name)): Path<(String, String)>,
    Query(query): Query<FileQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let session = find_ready(&state, &raw_uuid).await?;
    // Only files recorded on the session are served, never arbitrary keys.
    let file = files(&session)
        .into_iter()
        .find(|f| f.name == name)
        .ok_or(ApiError::NotFound(UNKNOWN_FILE))?;
    let uuid = session.get_str("uuid").map_err(|_| ApiError::Internal)?;
    let key = format!("{uuid}/{}", file.name);

    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .filter(|r| is_single_byte_range(r));
    let object = state
        .s3
        .get_object()
        .bucket(&state.bucket)
        .key(&key)
        .set_range(range.map(str::to_string))
        .send()
        .await;
    let object = match object {
        Ok(object) => object,
        Err(err) if err.raw_response().map(|r| r.status().as_u16()) == Some(416) => {
            return Ok((
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{}", file.size))],
            )
                .into_response());
        }
        Err(err) => {
            tracing::error!("failed to read {key}: {err:?}");
            return Err(ApiError::Internal);
        }
    };

    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, &file.content_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    if let Some(length) = object.content_length() {
        response = response.header(header::CONTENT_LENGTH, length);
    }
    if let Some(content_range) = object.content_range() {
        response = response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, content_range);
    }
    let active = can_run_script(&file.content_type);
    if active || query.download.as_deref() == Some("1") {
        response = response.header(header::CONTENT_DISPOSITION, attachment(&file.name));
    }
    if active {
        response = response.header(header::CONTENT_SECURITY_POLICY, "sandbox");
    }

    let body = futures_util::stream::unfold(object.body, |mut body| async move {
        body.next().await.map(|chunk| (chunk, body))
    });
    response
        .body(Body::from_stream(body))
        .map_err(|_| ApiError::Internal)
}

const UNKNOWN_FILE: &str = "unknown file";

/// Whether a browser opening a file of this (uploader-supplied) content type
/// could run script on our origin: HTML, XML in any flavour (SVG, XHTML, XSL,
/// `+xml`), JavaScript, or anything that isn't even a `type/subtype`. Such
/// files are always served as attachments, inside a CSP sandbox.
fn can_run_script(content_type: &str) -> bool {
    let essence = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let Some((kind, subtype)) = essence.split_once('/') else {
        return true;
    };
    kind.is_empty()
        || subtype.is_empty()
        || subtype == "html"
        || subtype.contains("xml")
        || subtype.contains("xsl")
        || subtype.contains("javascript")
        || subtype.contains("ecmascript")
        || matches!(subtype, "x-shockwave-flash" | "vnd.wap.wmlscript")
}

/// `bytes=a-b`, `bytes=a-` or `bytes=-n`. Multi-range requests are answered
/// with the whole file (allowed by RFC 9110), as S3 doesn't support them.
fn is_single_byte_range(range: &str) -> bool {
    let Some(spec) = range.strip_prefix("bytes=") else {
        return false;
    };
    let Some((start, end)) = spec.split_once('-') else {
        return false;
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    digits(start) && digits(end) && !(start.is_empty() && end.is_empty())
}

/// `attachment` with an ASCII fallback name plus the exact UTF-8 name (RFC 6266).
fn attachment(name: &str) -> String {
    let fallback: String = name
        .chars()
        .map(|c| match c {
            ' '..='~' if c != '"' && c != '\\' => c,
            _ => '_',
        })
        .collect();
    let mut encoded = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

/// What the public may know about a session.
enum Visible {
    Pending,
    Ready(Document),
}

/// Looks up a session the public may see. Every other session (unknown,
/// expired, malformed UUID, `cancelled`, or any future status) is
/// [`hidden`], so the public routes never reveal which UUIDs exist.
async fn find_visible(state: &AppState, raw_uuid: &str) -> Result<Visible, ApiError> {
    let session = sessions::find(state, raw_uuid)
        .await
        .map_err(|err| match err {
            ApiError::NotFound(_) => hidden(),
            other => other,
        })?;
    match session.get_str("status") {
        Ok("pending") => Ok(Visible::Pending),
        Ok("ready") => Ok(Visible::Ready(session)),
        _ => Err(hidden()),
    }
}

/// Like [`find_visible`], for routes that only make sense once files exist:
/// a pending session is as hidden as an unknown one.
async fn find_ready(state: &AppState, raw_uuid: &str) -> Result<Document, ApiError> {
    match find_visible(state, raw_uuid).await? {
        Visible::Ready(session) => Ok(session),
        Visible::Pending => Err(hidden()),
    }
}

/// The one 404 the public routes give for any session they won't show.
fn hidden() -> ApiError {
    ApiError::NotFound(sessions::UNKNOWN_SESSION)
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
