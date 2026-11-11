//! Seam A: upload limits (413), cleanup after a failed upload, retry, and
//! stored file names (sanitised, unique per session).

mod support;

use std::time::Duration;

use bytes::Bytes;
use futures_util::StreamExt;
use reqwest::{
    Body, Response,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use support::TestApp;

const UUID: &str = "3f2b8c1e-9a4d-4e7b-8c2a-1d5e6f7a8b9c";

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

async fn session_status(app: &TestApp, uuid: &str) -> String {
    let res = app
        .client
        .get(app.url(&format!("/api/kiosk/sessions/{uuid}")))
        .send()
        .await
        .unwrap();
    res.json::<Value>().await.unwrap()["status"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn upload(app: &TestApp, uuid: &str, form: Form) -> Response {
    app.client
        .post(app.url(&format!("/sessions/{uuid}/files")))
        .multipart(form)
        .send()
        .await
        .unwrap()
}

fn file(bytes: Vec<u8>, name: &str) -> Part {
    Part::bytes(bytes)
        .file_name(name.to_string())
        .mime_str("application/octet-stream")
        .unwrap()
}

/// `count` files of `size` bytes each, named `f0.bin`, `f1.bin`, ...
fn form_of(count: usize, size: usize) -> Form {
    (0..count).fold(Form::new().text("fullName", "Sara Ahmed"), |form, i| {
        form.part("files", file(vec![b'x'; size], &format!("f{i}.bin")))
    })
}

async fn assert_pending_and_empty(app: &TestApp, uuid: &str) {
    assert_eq!(session_status(app, uuid).await, "pending");
    assert_eq!(app.stored_keys(uuid).await, Vec::<String>::new());
}

#[tokio::test]
async fn more_files_than_the_limit_is_413_and_leaves_nothing_stored() {
    let app = TestApp::spawn_with(|c| c.max_session_files = 3).await;
    register(&app, UUID).await;

    let res = upload(&app, UUID, form_of(4, 10)).await;
    assert_eq!(res.status(), 413);
    assert_pending_and_empty(&app, UUID).await;

    let res = upload(&app, UUID, form_of(3, 10)).await;
    assert_eq!(res.status(), 200);
    assert_eq!(session_status(&app, UUID).await, "ready");
}

#[tokio::test]
async fn more_bytes_than_the_limit_in_total_is_413_and_leaves_nothing_stored() {
    let app = TestApp::spawn_with(|c| c.max_session_bytes = 100).await;
    register(&app, UUID).await;

    let res = upload(&app, UUID, form_of(2, 51)).await;
    assert_eq!(res.status(), 413);
    assert_pending_and_empty(&app, UUID).await;

    let res = upload(&app, UUID, form_of(2, 50)).await;
    assert_eq!(res.status(), 200);
    assert_eq!(session_status(&app, UUID).await, "ready");
}

#[tokio::test]
async fn the_size_limit_is_enforced_while_streaming_without_waiting_for_the_end() {
    let app = TestApp::spawn_with(|c| c.max_session_bytes = 1000).await;
    register(&app, UUID).await;

    // Sends more than the limit, then never finishes the body.
    let endless = futures_util::stream::iter([Ok::<_, std::io::Error>(Bytes::from(
        vec![b'x'; 4000],
    ))])
    .chain(futures_util::stream::pending());
    let part = Part::stream(Body::wrap_stream(endless))
        .file_name("endless.mp4")
        .mime_str("video/mp4")
        .unwrap();
    let form = Form::new().text("fullName", "Sara Ahmed").part("files", part);

    let res = tokio::time::timeout(Duration::from_secs(10), upload(&app, UUID, form))
        .await
        .expect("413 before the body ends");
    assert_eq!(res.status(), 413);
    assert_pending_and_empty(&app, UUID).await;
}

#[tokio::test]
async fn a_client_disconnect_mid_upload_leaves_nothing_stored_and_a_retry_succeeds() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;

    // The first file arrives completely; the client dies halfway through the
    // second, once the first is in MinIO.
    let (crash, crashed) = tokio::sync::oneshot::channel::<()>();
    let dying = futures_util::stream::iter([Ok(Bytes::from(vec![b'x'; 64 * 1024]))]).chain(
        futures_util::stream::once(async move {
            let _ = crashed.await;
            Err(std::io::Error::other("TouchDesigner crashed"))
        }),
    );
    let form = Form::new()
        .text("fullName", "Sara Ahmed")
        .part("files", file(vec![b'p'; 1000], "portrait.png"))
        .part(
            "files",
            Part::stream(Body::wrap_stream(dying)).file_name("clip.mp4"),
        );
    let request = app
        .client
        .post(app.url(&format!("/sessions/{UUID}/files")))
        .multipart(form)
        .send();
    let request = tokio::spawn(request);

    let portrait = format!("{UUID}/portrait.png");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while !app.stored_keys(UUID).await.contains(&portrait) {
        assert!(tokio::time::Instant::now() < deadline, "portrait never stored");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    crash.send(()).unwrap();
    assert!(request.await.unwrap().is_err(), "the request should have failed");

    // The backend notices the disconnect on its own; give it a moment.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while !app.stored_keys(UUID).await.is_empty() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_pending_and_empty(&app, UUID).await;

    let res = upload(&app, UUID, form_of(2, 1000)).await;
    assert_eq!(res.status(), 200);
    assert_eq!(session_status(&app, UUID).await, "ready");
    assert_eq!(
        app.stored_keys(UUID).await,
        [format!("{UUID}/f0.bin"), format!("{UUID}/f1.bin")]
    );
}
