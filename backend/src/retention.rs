//! Automatic deletion of visitor data after `RETENTION_DAYS`.
//!
//! At startup the backend ensures:
//! - a MongoDB TTL index on `sessions.createdAt`, and
//! - a MinIO bucket lifecycle rule expiring every object,
//!
//! both set to the configured number of days. Running this again is a no-op,
//! and a changed `RETENTION_DAYS` updates the existing index and rule in place.

use anyhow::{Context, Result};
use aws_sdk_s3::{
    error::ProvideErrorMetadata,
    types::{
        BucketLifecycleConfiguration, ExpirationStatus, LifecycleExpiration, LifecycleRule,
        LifecycleRuleFilter,
    },
};
use futures_util::TryStreamExt;
use mongodb::{
    IndexModel,
    bson::{Bson, Document, doc},
    options::IndexOptions,
};

use crate::sessions;

/// Name of the TTL index on `sessions.createdAt`.
const TTL_INDEX: &str = "createdAt_ttl";
/// ID of the bucket lifecycle rule this backend owns.
const LIFECYCLE_RULE_ID: &str = "sta-retention";

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

pub async fn ensure(
    db: &mongodb::Database,
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    days: u32,
) -> Result<()> {
    ensure_ttl_index(db, days)
        .await
        .context("ensuring the sessions TTL index")?;
    ensure_lifecycle_rule(s3, bucket, days)
        .await
        .context("ensuring the bucket lifecycle rule")?;
    Ok(())
}

async fn ensure_ttl_index(db: &mongodb::Database, days: u32) -> Result<()> {
    let ttl_secs = i64::try_from(u64::from(days) * SECONDS_PER_DAY)?;
    let sessions = db.collection::<Document>(sessions::COLLECTION);
    let key = doc! { "createdAt": 1 };

    // The collection already exists: `sessions::ensure_indexes` runs first.
    let existing: Vec<Document> = sessions
        .list_indexes()
        .await?
        .try_collect::<Vec<_>>()
        .await?
        .into_iter()
        .map(|model| {
            let mut spec = doc! { "key": model.keys };
            if let Some(ttl) = model.options.and_then(|o| o.expire_after) {
                spec.insert("expireAfterSeconds", ttl.as_secs() as i64);
            }
            spec
        })
        .collect();
    let current = existing
        .iter()
        .find(|spec| spec.get_document("key").ok() == Some(&key));

    match current {
        None => {
            sessions
                .create_index(
                    IndexModel::builder()
                        .keys(key)
                        .options(
                            IndexOptions::builder()
                                .name(TTL_INDEX.to_string())
                                .expire_after(std::time::Duration::from_secs(ttl_secs as u64))
                                .build(),
                        )
                        .build(),
                )
                .await?;
        }
        Some(spec) if expire_after_secs(spec) == Some(ttl_secs) => {}
        Some(_) => {
            db.run_command(doc! {
                "collMod": sessions::COLLECTION,
                "index": { "keyPattern": key, "expireAfterSeconds": ttl_secs },
            })
            .await?;
        }
    }
    Ok(())
}

fn expire_after_secs(spec: &Document) -> Option<i64> {
    match spec.get("expireAfterSeconds")? {
        Bson::Int32(n) => Some(i64::from(*n)),
        Bson::Int64(n) => Some(*n),
        Bson::Double(n) => Some(*n as i64),
        _ => None,
    }
}

/// Replaces this backend's rule (by ID) and keeps any other rules on the bucket.
async fn ensure_lifecycle_rule(s3: &aws_sdk_s3::Client, bucket: &str, days: u32) -> Result<()> {
    let ours = LifecycleRule::builder()
        .id(LIFECYCLE_RULE_ID)
        .status(ExpirationStatus::Enabled)
        .filter(LifecycleRuleFilter::builder().prefix("").build())
        .expiration(
            LifecycleExpiration::builder()
                .days(i32::try_from(days)?)
                .build(),
        )
        .build()?;

    let mut rules: Vec<LifecycleRule> = match s3
        .get_bucket_lifecycle_configuration()
        .bucket(bucket)
        .send()
        .await
    {
        Ok(config) => config.rules().to_vec(),
        Err(err) if err.code() == Some("NoSuchLifecycleConfiguration") => Vec::new(),
        Err(err) => return Err(err.into()),
    };
    if rules.iter().any(|rule| *rule == ours) {
        return Ok(());
    }
    rules.retain(|rule| rule.id() != Some(LIFECYCLE_RULE_ID));
    rules.push(ours);

    s3.put_bucket_lifecycle_configuration()
        .bucket(bucket)
        .lifecycle_configuration(
            BucketLifecycleConfiguration::builder()
                .set_rules(Some(rules))
                .build()?,
        )
        .send()
        .await?;
    Ok(())
}
