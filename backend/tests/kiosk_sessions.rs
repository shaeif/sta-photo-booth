//! Seam A: `POST /api/kiosk/sessions` — the kiosk registers a new session.

mod support;

use reqwest::Response;
use serde_json::{Value, json};
use support::TestApp;

const UUID: &str = "3f2b8c1e-9a4d-4e7b-8c2a-1d5e6f7a8b9c";

async fn register(app: &TestApp, body: Value) -> Response {
    app.client
        .post(app.url("/api/kiosk/sessions"))
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn registering_a_session_creates_it_as_pending() {
    let app = TestApp::spawn().await;

    let res = register(&app, json!({ "uuid": UUID, "fullName": "Sara Ahmed" })).await;

    assert_eq!(res.status(), 201);
    let body: Value = res.json().await.unwrap();
    assert_eq!(
        body,
        json!({ "uuid": UUID, "fullName": "Sara Ahmed", "status": "pending" })
    );
}

#[tokio::test]
async fn names_in_any_script_with_hyphens_apostrophes_and_spaces_are_accepted_and_trimmed() {
    let app = TestApp::spawn().await;
    let sixty = "a".repeat(60);
    let cases = [
        ("Anne-Marie O'Neil", "Anne-Marie O'Neil"),
        ("سارة أحمد", "سارة أحمد"),
        ("王小明", "王小明"),
        ("  José Ñúñez  ", "José Ñúñez"),
        // Decomposed form: "e" + U+0301 COMBINING ACUTE ACCENT.
        ("Rene\u{301}e", "Rene\u{301}e"),
        // iPad smart punctuation turns ' into a typographic apostrophe.
        ("D\u{2019}Arcy", "D\u{2019}Arcy"),
        (sixty.as_str(), sixty.as_str()),
    ];

    for (i, (input, stored)) in cases.into_iter().enumerate() {
        let uuid = format!("3f2b8c1e-9a4d-4e7b-8c2a-{i:012}");
        let res = register(&app, json!({ "uuid": uuid, "fullName": input })).await;
        assert_eq!(res.status(), 201, "name {input:?} should be accepted");
        let body: Value = res.json().await.unwrap();
        assert_eq!(body["fullName"], stored);
    }
}
