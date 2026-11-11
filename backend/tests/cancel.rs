//! Seam A: the operator's cancel (`POST /api/kiosk/sessions/{uuid}/cancel`)
//! and what a cancelled session looks like to uploads and the public routes.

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

async fn cancel(app: &TestApp, uuid: &str) -> Response {
    app.client
        .post(app.url(&format!("/api/kiosk/sessions/{uuid}/cancel")))
        .send()
        .await
        .unwrap()
}

async fn status(app: &TestApp, uuid: &str) -> Value {
    let res = app
        .client
        .get(app.url(&format!("/api/kiosk/sessions/{uuid}")))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

#[tokio::test]
async fn cancelling_a_pending_session_marks_it_cancelled_with_a_timestamp() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;
    let before = now_ms();

    let res = cancel(&app, UUID).await;

    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["uuid"], UUID);
    assert_eq!(body["status"], "cancelled");
    let cancelled_at = body["cancelledAt"]
        .as_str()
        .expect("cancelledAt is an RFC 3339 timestamp");
    let cancelled_at_ms = rfc3339_ms(cancelled_at);
    assert!(
        cancelled_at_ms >= before - 1000 && cancelled_at_ms <= now_ms() + 1000,
        "cancelledAt {cancelled_at} should be now"
    );

    assert_eq!(
        status(&app, UUID).await,
        json!({ "uuid": UUID, "status": "cancelled" })
    );
}

async fn upload(app: &TestApp, uuid: &str) -> Response {
    let file = |bytes: &'static [u8], name: &str, content_type: &str| {
        Part::bytes(bytes)
            .file_name(name.to_string())
            .mime_str(content_type)
            .unwrap()
    };
    let form = Form::new()
        .text("fullName", "Sara Ahmed")
        .part(
            "files",
            file(b"\x89PNG fake image", "portrait.png", "image/png"),
        )
        .part("files", file(b"fake mp4 bytes...", "clip.mp4", "video/mp4"));
    app.client
        .post(app.url(&format!("/sessions/{uuid}/files")))
        .multipart(form)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn a_ready_session_cannot_be_cancelled() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;
    assert_eq!(upload(&app, UUID).await.status(), 200);

    let res = cancel(&app, UUID).await;

    assert_eq!(res.status(), 409);
    assert_eq!(
        status(&app, UUID).await,
        json!({ "uuid": UUID, "status": "ready" })
    );
}

#[tokio::test]
async fn cancelling_twice_is_a_conflict() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;
    assert_eq!(cancel(&app, UUID).await.status(), 200);

    let res = cancel(&app, UUID).await;

    assert_eq!(res.status(), 409);
    assert_eq!(status(&app, UUID).await["status"], "cancelled");
}

#[tokio::test]
async fn cancelling_an_unknown_session_is_404() {
    let app = TestApp::spawn().await;

    assert_eq!(cancel(&app, UUID).await.status(), 404);
    assert_eq!(cancel(&app, "not-a-uuid").await.status(), 404);
}

#[tokio::test]
async fn a_late_upload_to_a_cancelled_session_is_rejected_and_nothing_is_stored() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;
    assert_eq!(cancel(&app, UUID).await.status(), 200);

    let res = upload(&app, UUID).await;

    assert_eq!(res.status(), 409);
    assert_eq!(app.stored_keys(UUID).await, Vec::<String>::new());
    assert_eq!(status(&app, UUID).await["status"], "cancelled");
}

async fn get(app: &TestApp, path: &str) -> Response {
    app.client.get(app.url(path)).send().await.unwrap()
}

/// Status, content type and body of a response, for comparing 404s byte for byte.
async fn snapshot(res: Response) -> (u16, String, Vec<u8>) {
    let status = res.status().as_u16();
    let content_type = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    (status, content_type, res.bytes().await.unwrap().to_vec())
}

#[tokio::test]
async fn public_routes_treat_a_cancelled_session_exactly_like_an_unknown_one() {
    let app = TestApp::spawn().await;
    register(&app, UUID).await;
    assert_eq!(cancel(&app, UUID).await.status(), 200);
    let unknown = "0d6a1f3e-2b4c-4d5e-8f9a-0b1c2d3e4f5a";

    for suffix in ["", "/files/portrait.png"] {
        let reference =
            snapshot(get(&app, &format!("/public/sessions/{unknown}{suffix}")).await).await;
        assert_eq!(reference.0, 404);
        let cancelled =
            snapshot(get(&app, &format!("/public/sessions/{UUID}{suffix}")).await).await;
        assert_eq!(cancelled, reference, "{suffix:?}");
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn rfc3339_ms(s: &str) -> i64 {
    mongodb::bson::DateTime::parse_rfc3339_str(s)
        .unwrap_or_else(|e| panic!("{s:?} is not RFC 3339: {e}"))
        .timestamp_millis()
}
