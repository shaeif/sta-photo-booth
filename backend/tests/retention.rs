//! Retention: startup sets up automatic expiry of visitor data.
//!
//! Expiry itself can't be fast-forwarded, so these tests peek at the
//! MongoDB indexes and the MinIO bucket lifecycle configuration directly
//! (the one allowed peek past the HTTP boundary, per the spec).

mod support;

use futures_util::TryStreamExt;
use mongodb::bson::{Document, doc};
use support::TestApp;

const DAY: i64 = 24 * 60 * 60;

/// Every index on `sessions` whose key is exactly `{createdAt: 1}`, as
/// `(expireAfterSeconds, raw index spec)`.
async fn ttl_indexes(app: &TestApp) -> Vec<(Option<i64>, Document)> {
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
        .filter(|spec| spec.get_document("key").ok() == Some(&doc! { "createdAt": 1 }))
        .map(|spec| {
            let ttl = spec.get("expireAfterSeconds").and_then(|v| match v {
                mongodb::bson::Bson::Int32(n) => Some(*n as i64),
                mongodb::bson::Bson::Int64(n) => Some(*n),
                mongodb::bson::Bson::Double(n) => Some(*n as i64),
                _ => None,
            });
            (ttl, spec)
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

#[tokio::test]
async fn startup_sets_up_expiry_after_retention_days() {
    let app = TestApp::spawn_with(|cfg| cfg.retention_days = 30).await;

    app.s3()
        .head_bucket()
        .bucket(&app.config.s3_bucket)
        .send()
        .await
        .expect("bucket exists");

    let ttl: Vec<_> = ttl_indexes(&app)
        .await
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert_eq!(ttl, vec![Some(30 * DAY)]);

    assert_eq!(
        lifecycle_rules(&app).await,
        vec![(true, String::new(), Some(30))]
    );
}

#[tokio::test]
async fn restarting_leaves_exactly_one_index_and_one_rule() {
    let mut app = TestApp::spawn_with(|cfg| cfg.retention_days = 30).await;

    app.restart_with(|_| {}).await;
    app.restart_with(|_| {}).await;

    let ttl: Vec<_> = ttl_indexes(&app)
        .await
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert_eq!(ttl, vec![Some(30 * DAY)]);
    assert_eq!(
        lifecycle_rules(&app).await,
        vec![(true, String::new(), Some(30))]
    );
    let res = app.client.get(app.url("/api/health")).send().await.unwrap();
    assert_eq!(res.status(), 200);
}

#[tokio::test]
async fn changing_retention_days_and_restarting_updates_index_and_rule() {
    let mut app = TestApp::spawn_with(|cfg| cfg.retention_days = 30).await;

    app.restart_with(|cfg| cfg.retention_days = 7).await;

    let ttl: Vec<_> = ttl_indexes(&app)
        .await
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert_eq!(ttl, vec![Some(7 * DAY)]);
    assert_eq!(
        lifecycle_rules(&app).await,
        vec![(true, String::new(), Some(7))]
    );
}
