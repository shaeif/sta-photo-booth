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
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    error::ApiError,
    file_names,
    sessions::{self, Session, SessionStatus, StoredFile},
};

/// Body of `GET /public/sessions/{uuid}`: `{status: "pending"}` or
/// `{status: "ready", fullName, files, expiresAt}`. A pending session's name
/// and files are never revealed. `expiresAt` is an RFC 3339 UTC timestamp
/// (`RETENTION_HOURS` after the upload), for the download page's countdown.
#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum PublicSession {
    Pending,
    Ready {
        #[serde(rename = "fullName")]
        full_name: String,
        files: Vec<StoredFile>,
        #[serde(rename = "expiresAt")]
        expires_at: String,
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
            expires_at: session
                .expires_at
                .try_to_rfc3339_string()
                .map_err(|_| ApiError::Internal)?,
            full_name: session.full_name,
            files: session.files,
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
    let file = session
        .files
        .iter()
        .find(|f| f.name == name)
        .ok_or(ApiError::NotFound(UNKNOWN_FILE))?;
    let key = file_names::object_key(&session.uuid, &file.name);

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
    Ready(Session),
}

/// Looks up a session the public may see. Every other session (unknown,
/// expired — including past `expiresAt` but not yet removed by MongoDB's
/// TTL monitor — malformed UUID, or `cancelled`) is
/// [`hidden`], so the public routes never reveal which UUIDs exist.
async fn find_visible(state: &AppState, raw_uuid: &str) -> Result<Visible, ApiError> {
    let session = sessions::find(state, raw_uuid)
        .await
        .map_err(|err| match err {
            ApiError::NotFound(_) => hidden(),
            other => other,
        })?;
    if mongodb::bson::DateTime::now() >= session.expires_at {
        return Err(hidden());
    }
    match session.status {
        SessionStatus::Pending => Ok(Visible::Pending),
        SessionStatus::Ready => Ok(Visible::Ready(session)),
        SessionStatus::Cancelled => Err(hidden()),
    }
}

/// Like [`find_visible`], for routes that only make sense once files exist:
/// a pending session is as hidden as an unknown one.
async fn find_ready(state: &AppState, raw_uuid: &str) -> Result<Session, ApiError> {
    match find_visible(state, raw_uuid).await? {
        Visible::Ready(session) => Ok(session),
        Visible::Pending => Err(hidden()),
    }
}

/// The one 404 the public routes give for any session they won't show.
fn hidden() -> ApiError {
    ApiError::NotFound(sessions::UNKNOWN_SESSION)
}
