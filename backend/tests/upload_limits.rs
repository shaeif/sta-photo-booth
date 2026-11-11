//! Seam A: upload limits (413), cleanup after a failed upload, retry, and
//! stored file names (sanitised, unique per session).

mod support;

use std::time::Duration;

use bytes::Bytes;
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
