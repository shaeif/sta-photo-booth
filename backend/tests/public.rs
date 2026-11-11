//! Seam A: the public, read-only download API used by page 3
//! (`GET /public/sessions/{uuid}` and `GET /public/sessions/{uuid}/files/{name}`).

mod support;

use reqwest::{
    Response,
    header::{ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE},
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use support::TestApp;

const UUID: &str = "3f2b8c1e-9a4d-4e7b-8c2a-1d5e6f7a8b9c";

const PORTRAIT: &[u8] = b"\x89PNG\r\n\x1a\n not really a png, but bytes are bytes";

/// 1 MiB of non-repeating bytes, so offsets in range responses are checkable.
fn video_bytes() -> Vec<u8> {
    (0..1024 * 1024u32).map(|i| (i % 251) as u8).collect()
}

async fn ready_session(app: &TestApp) {
    let res = app
        .client
        .post(app.url("/api/kiosk/sessions"))
        .json(&json!({ "uuid": UUID, "fullName": "Sara Ahmed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);

    let form = Form::new()
        .text("fullName", "Sara Ahmed")
        .part("files", part(PORTRAIT.to_vec(), "portrait.png", "image/png"))
        .part("files", part(video_bytes(), "clip.mp4", "video/mp4"))
        .part(
            "files",
            part(b"tarball".to_vec(), "render data.tar.gz", "application/gzip"),
        );
    let res = app
        .client
        .post(app.url(&format!("/sessions/{UUID}/files")))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
}

fn part(bytes: Vec<u8>, name: &str, content_type: &str) -> Part {
    Part::bytes(bytes)
        .file_name(name.to_string())
        .mime_str(content_type)
        .unwrap()
}

async fn get(app: &TestApp, path: &str) -> Response {
    app.client.get(app.url(path)).send().await.unwrap()
}

fn header<'a>(res: &'a Response, name: impl reqwest::header::AsHeaderName) -> &'a str {
    res.headers()
        .get(name)
        .map(|v| v.to_str().unwrap())
        .unwrap_or("")
}

#[tokio::test]
async fn a_ready_session_lists_the_visitors_name_and_files() {
    let app = TestApp::spawn().await;
    ready_session(&app).await;

    let res = get(&app, &format!("/public/sessions/{UUID}")).await;
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({
            "fullName": "Sara Ahmed",
            "status": "ready",
            "files": [
                { "name": "portrait.png", "contentType": "image/png", "size": PORTRAIT.len() },
                { "name": "clip.mp4", "contentType": "video/mp4", "size": 1024 * 1024 },
                { "name": "render data.tar.gz", "contentType": "application/gzip", "size": 7 },
            ]
        })
    );
}

#[tokio::test]
async fn each_file_downloads_byte_identical_with_its_content_type_and_length() {
    let app = TestApp::spawn().await;
    ready_session(&app).await;

    for (path, content_type, bytes) in [
        ("portrait.png", "image/png", PORTRAIT.to_vec()),
        ("clip.mp4", "video/mp4", video_bytes()),
        ("render%20data.tar.gz", "application/gzip", b"tarball".to_vec()),
    ] {
        let res = get(&app, &format!("/public/sessions/{UUID}/files/{path}")).await;
        assert_eq!(res.status(), 200, "{path}");
        assert_eq!(header(&res, CONTENT_TYPE), content_type, "{path}");
        assert_eq!(header(&res, CONTENT_LENGTH), bytes.len().to_string(), "{path}");
        assert_eq!(header(&res, ACCEPT_RANGES), "bytes", "{path}");
        assert_eq!(header(&res, CONTENT_DISPOSITION), "", "{path} shows inline");
        assert!(res.bytes().await.unwrap() == bytes, "{path} is byte-identical");
    }
}
