mod support;

use serde_json::{Value, json};
use support::TestApp;

#[tokio::test]
async fn health_reports_mongodb_and_storage_reachable() {
    let app = TestApp::spawn().await;

    let res = app.client.get(app.url("/api/health")).send().await.unwrap();

    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(
        body,
        json!({ "status": "ok", "mongodb": "ok", "storage": "ok" })
    );
}
