//! Seam A: TouchDesigner's upload (`POST /sessions/{uuid}/files`) and the
//! kiosk's status poll (`GET /api/kiosk/sessions/{uuid}`).

mod support;

use reqwest::{
    Response,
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

async fn status(app: &TestApp, uuid: &str) -> Response {
    app.client
        .get(app.url(&format!("/api/kiosk/sessions/{uuid}")))
        .send()
        .await
        .unwrap()
}

async fn upload(app: &TestApp, uuid: &str, form: Form) -> Response {
    app.client
        .post(app.url(&format!("/sessions/{uuid}/files")))
        .multipart(form)
        .send()
        .await
        .unwrap()
}

fn file(bytes: &'static [u8], name: &str, content_type: &str) -> Part {
    Part::bytes(bytes)
        .file_name(name.to_string())
        .mime_str(content_type)
        .unwrap()
}

fn sample_form() -> Form {
    Form::new()
        .text("fullName", "Sara Ahmed")
        .part(
            "files",
            file(b"\x89PNG fake image", "portrait.png", "image/png"),
        )
        .part("files", file(b"fake mp4 bytes...", "clip.mp4", "video/mp4"))
        .part(
            "files",
            file(b"anything at all", "notes.bin", "application/octet-stream"),
        )
}

#[tokio::test]
async fn a_registered_session_is_pending_until_its_files_are_uploaded_then_ready() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;

    let res = status(&app, UUID).await;
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({ "uuid": UUID, "status": "pending" })
    );

    let res = upload(&app, UUID, sample_form()).await;
    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["status"], "ready");
    assert_eq!(
        body["files"],
        json!([
            { "name": "portrait.png", "contentType": "image/png", "size": 15 },
            { "name": "clip.mp4", "contentType": "video/mp4", "size": 17 },
            { "name": "notes.bin", "contentType": "application/octet-stream", "size": 15 },
        ])
    );

    let res = status(&app, UUID).await;
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({ "uuid": UUID, "status": "ready" })
    );
}

#[tokio::test]
async fn unknown_sessions_are_404_for_status_and_upload() {
    let app = TestApp::spawn().await;

    for uuid in [UUID, "not-a-uuid"] {
        let res = status(&app, uuid).await;
        assert_eq!(res.status(), 404, "status of {uuid}");

        let res = upload(&app, uuid, sample_form()).await;
        assert_eq!(res.status(), 404, "upload to {uuid}");
    }
}

#[tokio::test]
async fn a_second_upload_is_rejected_with_409_and_the_session_stays_ready() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;
    assert_eq!(upload(&app, UUID, sample_form()).await.status(), 200);

    let res = upload(&app, UUID, sample_form()).await;
    assert_eq!(res.status(), 409);

    let res = status(&app, UUID).await;
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({ "uuid": UUID, "status": "ready" })
    );
}

#[tokio::test]
async fn an_upload_without_files_is_rejected_with_400_and_the_session_stays_pending() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;

    let res = upload(&app, UUID, Form::new().text("fullName", "Sara Ahmed")).await;
    assert_eq!(res.status(), 400);

    let res = app
        .client
        .post(app.url(&format!("/sessions/{UUID}/files")))
        .json(&json!({ "fullName": "Sara Ahmed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);

    let res = status(&app, UUID).await;
    assert_eq!(res.json::<Value>().await.unwrap()["status"], "pending");
    assert_eq!(upload(&app, UUID, sample_form()).await.status(), 200);
}

#[tokio::test]
async fn status_accepts_the_uuid_in_upper_case() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;

    let res = status(&app, &UUID.to_uppercase()).await;
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Value>().await.unwrap()["status"], "pending");
}
