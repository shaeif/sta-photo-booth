//! Retention: visitor data is deleted `RETENTION_HOURS` after each upload.
//!
//! Expiry itself can't be fast-forwarded, so these tests peek at the
//! MongoDB indexes, session documents and the MinIO bucket lifecycle
//! configuration directly (the one allowed peek past the HTTP boundary, per
//! the spec), and move `expiresAt` into the past to check what the public sees.

mod support;

use futures_util::TryStreamExt;
use mongodb::bson::{Bson, DateTime, Document, doc};
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};
use support::TestApp;

const UUID: &str = "3f2b8c1e-9a4d-4e7b-8c2a-1d5e6f7a8b9c";
const HOUR_MS: i64 = 60 * 60 * 1000;

/// Every TTL index on `sessions`, as `(key, expireAfterSeconds)`.
async fn ttl_indexes(app: &TestApp) -> Vec<(Document, i64)> {
    let db = app.mongo_db().await;
    let specs: Vec<Document> = db
        .run_cursor_command(doc! { "listIndexes": "sessions" })
        .await
        .expect("listIndexes")
        .try_collect()
        .await
        .expect("read indexes");
    specs
        .into_iter()
        .filter_map(|spec| {
            let ttl = match spec.get("expireAfterSeconds")? {
                Bson::Int32(n) => *n as i64,
                Bson::Int64(n) => *n,
                Bson::Double(n) => *n as i64,
                _ => return None,
            };
            Some((spec.get_document("key").unwrap().clone(), ttl))
        })
        .collect()
}

/// Every lifecycle rule on the bucket, as `(enabled, prefix, expiration days)`.
async fn lifecycle_rules(app: &TestApp) -> Vec<(bool, String, Option<i32>)> {
    let lifecycle = app
        .s3()
        .get_bucket_lifecycle_configuration()
        .bucket(&app.config.s3_bucket)
        .send()
        .await
        .expect("get bucket lifecycle");
    lifecycle
        .rules()
        .iter()
        .map(|rule| {
            let enabled = rule.status().as_str() == "Enabled";
            let prefix = rule
                .filter()
                .and_then(|f| f.prefix())
                .unwrap_or_default()
                .to_string();
            let days = rule.expiration().and_then(|e| e.days());
            (enabled, prefix, days)
        })
        .collect()
}

async fn session_doc(app: &TestApp, uuid: &str) -> Document {
    app.mongo_db()
        .await
        .collection::<Document>("sessions")
        .find_one(doc! { "uuid": uuid })
        .await
        .unwrap()
        .expect("session document")
}

async fn register(app: &TestApp) {
    let res = app
        .client
        .post(app.url("/api/kiosk/sessions"))
        .json(&json!({ "uuid": UUID, "fullName": "Sara Ahmed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
}

async fn upload(app: &TestApp) {
    let form = Form::new().part(
        "files",
        Part::bytes(b"png".to_vec())
            .file_name("portrait.png")
            .mime_str("image/png")
            .unwrap(),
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

#[tokio::test]
async fn startup_sets_up_a_ttl_index_on_expires_at_and_a_lifecycle_rule() {
    let app = TestApp::spawn_with(|cfg| cfg.retention_hours = 72).await;

    app.s3()
        .head_bucket()
        .bucket(&app.config.s3_bucket)
        .send()
        .await
        .expect("bucket exists");
    assert_eq!(ttl_indexes(&app).await, vec![(doc! { "expiresAt": 1 }, 0)]);
    assert_eq!(
        lifecycle_rules(&app).await,
        vec![(true, String::new(), Some(3))]
    );
}

#[tokio::test]
async fn restarting_leaves_exactly_one_index_and_one_rule() {
    let mut app = TestApp::spawn_with(|cfg| cfg.retention_hours = 72).await;

    app.restart_with(|_| {}).await;
    app.restart_with(|_| {}).await;

    assert_eq!(ttl_indexes(&app).await, vec![(doc! { "expiresAt": 1 }, 0)]);
    assert_eq!(
        lifecycle_rules(&app).await,
        vec![(true, String::new(), Some(3))]
    );
    let res = app.client.get(app.url("/api/health")).send().await.unwrap();
    assert_eq!(res.status(), 200);
}

#[tokio::test]
async fn changing_retention_hours_updates_the_rule_rounded_up_to_days() {
    let mut app = TestApp::spawn_with(|cfg| cfg.retention_hours = 72).await;

    app.restart_with(|cfg| cfg.retention_hours = 100).await;

    assert_eq!(ttl_indexes(&app).await, vec![(doc! { "expiresAt": 1 }, 0)]);
    assert_eq!(
        lifecycle_rules(&app).await,
        vec![(true, String::new(), Some(5))]
    );
}

#[tokio::test]
async fn startup_replaces_the_old_created_at_index_and_backfills_expires_at() {
    let mut app = TestApp::spawn().await;
    let sessions = app.mongo_db().await.collection::<Document>("sessions");
    sessions.drop_index("expiresAt_ttl").await.unwrap();
    sessions
        .create_index(
            mongodb::IndexModel::builder()
                .keys(doc! { "createdAt": 1 })
                .options(
                    mongodb::options::IndexOptions::builder()
                        .name("createdAt_ttl".to_string())
                        .expire_after(std::time::Duration::from_secs(30 * 24 * 3600))
                        .build(),
                )
                .build(),
        )
        .await
        .unwrap();
    let created = DateTime::from_millis(1_800_000_000_000);
    let ready = DateTime::from_millis(1_800_000_000_000 + 5 * HOUR_MS);
    sessions
        .insert_many([
            doc! { "uuid": "old-ready", "fullName": "A", "status": "ready", "files": [],
            "createdAt": created, "readyAt": ready },
            doc! { "uuid": "old-pending", "fullName": "B", "status": "pending", "files": [],
            "createdAt": created },
        ])
        .await
        .unwrap();

    app.restart_with(|cfg| cfg.retention_hours = 72).await;

    assert_eq!(ttl_indexes(&app).await, vec![(doc! { "expiresAt": 1 }, 0)]);
    let expires = |d: Document| d.get_datetime("expiresAt").unwrap().timestamp_millis();
    assert_eq!(
        expires(session_doc(&app, "old-ready").await),
        ready.timestamp_millis() + 72 * HOUR_MS
    );
    assert_eq!(
        expires(session_doc(&app, "old-pending").await),
        created.timestamp_millis() + 72 * HOUR_MS
    );
}

#[tokio::test]
async fn data_expires_retention_hours_after_the_upload() {
    let app = TestApp::spawn_with(|cfg| cfg.retention_hours = 72).await;
    register(&app).await;

    let pending = session_doc(&app, UUID).await;
    let created = pending
        .get_datetime("createdAt")
        .unwrap()
        .timestamp_millis();
    assert_eq!(
        pending
            .get_datetime("expiresAt")
            .unwrap()
            .timestamp_millis(),
        created + 72 * HOUR_MS
    );

    upload(&app).await;

    let ready = session_doc(&app, UUID).await;
    let ready_at = ready.get_datetime("readyAt").unwrap().timestamp_millis();
    let expires_at = ready.get_datetime("expiresAt").unwrap().timestamp_millis();
    assert_eq!(expires_at, ready_at + 72 * HOUR_MS);

    let body: Value = app
        .client
        .get(app.url(&format!("/public/sessions/{UUID}")))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        body["expiresAt"],
        DateTime::from_millis(expires_at)
            .try_to_rfc3339_string()
            .unwrap()
    );
}

#[tokio::test]
async fn a_session_past_expires_at_is_hidden_before_mongodb_deletes_it() {
    let app = TestApp::spawn().await;
    register(&app).await;
    upload(&app).await;

    // MongoDB's TTL monitor can take a minute to delete a document past its
    // expiresAt; the public routes must hide it straight away.
    app.mongo_db()
        .await
        .collection::<Document>("sessions")
        .update_one(
            doc! { "uuid": UUID },
            doc! { "$set": { "expiresAt": DateTime::from_millis(DateTime::now().timestamp_millis() - 1000) } },
        )
        .await
        .unwrap();

    let get = |path: String| app.client.get(app.url(&path)).send();
    assert_eq!(
        get(format!("/public/sessions/{UUID}"))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        get(format!("/public/sessions/{UUID}/files/portrait.png"))
            .await
            .unwrap()
            .status(),
        404
    );
}
