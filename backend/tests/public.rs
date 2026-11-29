//! Seam A: the public, read-only download API used by page 3
//! (`GET /public/sessions/{uuid}` and `GET /public/sessions/{uuid}/files/{name}`).

mod support;

use reqwest::{
    Response,
    header::{
        ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
    },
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
        .part(
            "files",
            part(PORTRAIT.to_vec(), "portrait.png", "image/png"),
        )
        .part("files", part(video_bytes(), "clip.mp4", "video/mp4"))
        .part(
            "files",
            part(
                b"tarball".to_vec(),
                "render data.tar.gz",
                "application/gzip",
            ),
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

fn header(res: &Response, name: impl reqwest::header::AsHeaderName) -> &str {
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
    let mut body = res.json::<Value>().await.unwrap();
    // The expiry countdown is covered in tests/retention.rs.
    assert!(body.as_object_mut().unwrap().remove("expiresAt").is_some());
    assert_eq!(
        body,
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
        (
            "render%20data.tar.gz",
            "application/gzip",
            b"tarball".to_vec(),
        ),
    ] {
        let res = get(&app, &format!("/public/sessions/{UUID}/files/{path}")).await;
        assert_eq!(res.status(), 200, "{path}");
        assert_eq!(header(&res, CONTENT_TYPE), content_type, "{path}");
        assert_eq!(
            header(&res, CONTENT_LENGTH),
            bytes.len().to_string(),
            "{path}"
        );
        assert_eq!(header(&res, ACCEPT_RANGES), "bytes", "{path}");
        assert_eq!(header(&res, CONTENT_DISPOSITION), "", "{path} shows inline");
        assert!(
            res.bytes().await.unwrap() == bytes,
            "{path} is byte-identical"
        );
    }
}

async fn get_range(app: &TestApp, path: &str, range: &str) -> Response {
    app.client
        .get(app.url(path))
        .header(RANGE, range)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn range_requests_return_206_with_just_the_requested_bytes() {
    let app = TestApp::spawn().await;
    ready_session(&app).await;
    let video = video_bytes();
    let path = format!("/public/sessions/{UUID}/files/clip.mp4");

    // iOS Safari probes with `bytes=0-1` before it will play a video inline,
    // then asks for open-ended and suffix ranges while seeking.
    for (range, start, end) in [
        ("bytes=0-1", 0, 1),
        ("bytes=1000-1999", 1000, 1999),
        ("bytes=1048000-", 1048000, 1048575),
        ("bytes=-10", 1048566, 1048575),
    ] {
        let res = get_range(&app, &path, range).await;
        assert_eq!(res.status(), 206, "{range}");
        assert_eq!(header(&res, CONTENT_TYPE), "video/mp4", "{range}");
        assert_eq!(
            header(&res, CONTENT_RANGE),
            format!("bytes {start}-{end}/1048576"),
            "{range}"
        );
        assert_eq!(
            header(&res, CONTENT_LENGTH),
            (end - start + 1).to_string(),
            "{range}"
        );
        assert!(
            res.bytes().await.unwrap() == video[start..=end],
            "{range} returns those bytes"
        );
    }
}

#[tokio::test]
async fn a_range_past_the_end_is_416() {
    let app = TestApp::spawn().await;
    ready_session(&app).await;

    let path = format!("/public/sessions/{UUID}/files/clip.mp4");
    let res = get_range(&app, &path, "bytes=2000000-").await;
    assert_eq!(res.status(), 416);
    assert_eq!(header(&res, CONTENT_RANGE), "bytes */1048576");
}

#[tokio::test]
async fn download_1_asks_the_browser_to_save_the_file_under_its_name() {
    let app = TestApp::spawn().await;
    ready_session(&app).await;

    let res = get(
        &app,
        &format!("/public/sessions/{UUID}/files/render%20data.tar.gz?download=1"),
    )
    .await;
    assert_eq!(res.status(), 200);
    assert_eq!(
        header(&res, CONTENT_DISPOSITION),
        "attachment; filename=\"render data.tar.gz\"; filename*=UTF-8''render%20data.tar.gz"
    );
    assert_eq!(header(&res, CONTENT_TYPE), "application/gzip");
    assert!(res.bytes().await.unwrap() == b"tarball"[..]);
}

#[tokio::test]
async fn files_not_in_the_session_are_404() {
    let app = TestApp::spawn().await;
    ready_session(&app).await;

    for name in ["nope.png", "..%2Fother", "%2E%2E"] {
        let res = get(&app, &format!("/public/sessions/{UUID}/files/{name}")).await;
        assert_eq!(res.status(), 404, "{name}");
    }
}

#[tokio::test]
async fn files_are_served_under_their_stored_names_not_the_uploaded_ones() {
    let app = TestApp::spawn().await;
    let res = app
        .client
        .post(app.url("/api/kiosk/sessions"))
        .json(&json!({ "uuid": UUID, "fullName": "Sara Ahmed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let form = Form::new()
        .part("files", part(b"one".to_vec(), "photo.png", "image/png"))
        .part("files", part(b"two".to_vec(), "photo.png", "image/png"));
    let res = app
        .client
        .post(app.url(&format!("/sessions/{UUID}/files")))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);

    let listed: Value = get(&app, &format!("/public/sessions/{UUID}"))
        .await
        .json()
        .await
        .unwrap();
    let names: Vec<&str> = listed["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 2);
    assert_ne!(names[0], names[1], "duplicate uploads get distinct names");

    for (name, bytes) in names.iter().zip([&b"one"[..], &b"two"[..]]) {
        let res = get(&app, &format!("/public/sessions/{UUID}/files/{name}")).await;
        assert_eq!(res.status(), 200, "{name}");
        assert!(res.bytes().await.unwrap() == bytes, "{name}");
    }
}

async fn register(app: &TestApp, uuid: &str) {
    let res = app
        .client
        .post(app.url("/api/kiosk/sessions"))
        .json(&json!({ "uuid": uuid, "fullName": "Sara Ahmed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
}

#[tokio::test]
async fn a_pending_session_reveals_only_that_it_is_pending() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;

    let res = get(&app, &format!("/public/sessions/{UUID}")).await;
    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body, json!({ "status": "pending" }));
}

/// Status, content type and body of a response, for comparing 404s byte for byte.
async fn snapshot(res: Response) -> (u16, String, Vec<u8>) {
    let status = res.status().as_u16();
    let content_type = header(&res, CONTENT_TYPE).to_string();
    (status, content_type, res.bytes().await.unwrap().to_vec())
}

#[tokio::test]
async fn unknown_and_pending_sessions_get_the_same_404_on_both_routes() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;
    let unknown = "0d6a1f3e-2b4c-4d5e-8f9a-0b1c2d3e4f5a";

    let reference = snapshot(get(&app, &format!("/public/sessions/{unknown}")).await).await;
    assert_eq!(reference.0, 404);

    for path in [
        format!("/public/sessions/{unknown}/files/portrait.png"),
        // A malformed UUID is just another unknown one.
        "/public/sessions/not-a-uuid".to_string(),
        "/public/sessions/not-a-uuid/files/portrait.png".to_string(),
        // The files of a pending session don't exist yet, publicly.
        format!("/public/sessions/{UUID}/files/portrait.png"),
    ] {
        assert_eq!(snapshot(get(&app, &path).await).await, reference, "{path}");
    }
}

#[tokio::test]
async fn every_file_response_forbids_content_sniffing() {
    let app = TestApp::spawn().await;
    ready_session(&app).await;

    for path in [
        "portrait.png",
        "clip.mp4",
        "render%20data.tar.gz?download=1",
    ] {
        let res = get(&app, &format!("/public/sessions/{UUID}/files/{path}")).await;
        assert_eq!(res.status(), 200, "{path}");
        assert_eq!(header(&res, "x-content-type-options"), "nosniff", "{path}");
    }
}

#[tokio::test]
async fn files_that_could_run_script_on_our_origin_are_only_ever_downloaded() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;
    let active = [
        ("page.html", "text/html"),
        ("page2.html", "Text/HTML; charset=utf-8"),
        ("page.xhtml", "application/xhtml+xml"),
        ("drawing.svg", "image/svg+xml"),
        ("data.xml", "application/xml"),
        ("feed.xml", "application/atom+xml"),
        ("script.js", "application/javascript"),
        ("script2.js", "text/javascript"),
        ("style.xsl", "text/xsl"),
    ];
    let form = active
        .iter()
        .fold(Form::new(), |form, (file_name, content_type)| {
            form.part(
                "files",
                part(
                    b"<script>alert(1)</script>".to_vec(),
                    file_name,
                    content_type,
                ),
            )
        });
    let res = app
        .client
        .post(app.url(&format!("/sessions/{UUID}/files")))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);

    for (file_name, _) in active {
        let res = get(&app, &format!("/public/sessions/{UUID}/files/{file_name}")).await;
        assert_eq!(res.status(), 200, "{file_name}");
        assert_eq!(
            header(&res, CONTENT_DISPOSITION),
            format!("attachment; filename=\"{file_name}\"; filename*=UTF-8''{file_name}"),
            "{file_name}"
        );
        assert_eq!(
            header(&res, "content-security-policy"),
            "sandbox",
            "{file_name}"
        );
        assert_eq!(
            header(&res, "x-content-type-options"),
            "nosniff",
            "{file_name}"
        );
    }
}

#[tokio::test]
async fn passive_media_still_shows_inline_without_a_sandbox() {
    let app = TestApp::spawn().await;
    ready_session(&app).await;

    for path in ["portrait.png", "clip.mp4"] {
        let res = get(&app, &format!("/public/sessions/{UUID}/files/{path}")).await;
        assert_eq!(header(&res, CONTENT_DISPOSITION), "", "{path}");
        assert_eq!(header(&res, "content-security-policy"), "", "{path}");
    }
}
