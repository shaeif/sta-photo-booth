//! Automatic deletion of visitor data `RETENTION_HOURS` (default 72) after
//! each upload.
//!
//! Every session document carries an `expiresAt`: on registration it is
//! `createdAt + RETENTION_HOURS` (so a render that never arrives is cleaned
//! up), and TouchDesigner's upload resets it to `readyAt + RETENTION_HOURS`.
//! At startup the backend ensures:
//! - a MongoDB TTL index on `sessions.expiresAt` (`expireAfterSeconds: 0`),
//!   replacing the older `createdAt` TTL index if one exists,
//! - `expiresAt` on older documents that predate it (from `readyAt`, else
//!   `createdAt`), and
//! - a MinIO bucket lifecycle rule expiring every object `RETENTION_HOURS`
//!   after it was uploaded, rounded up to whole days (S3 lifecycle rules only
//!   count in days).
//!
//! MongoDB's TTL monitor only runs about once a minute, and MinIO's lifecycle
//! scan less often, so the public routes also hide a session as soon as its
//! `expiresAt` has passed; its files are then unreachable even before they are
//! deleted. Running this again is a no-op. A changed `RETENTION_HOURS` applies
//! to sessions registered or uploaded after the restart, and updates the
//! lifecycle rule in place.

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
    bson::{DateTime, Document, doc},
    options::IndexOptions,
};

use crate::sessions;

/// Name of the TTL index on `sessions.expiresAt`.
const TTL_INDEX: &str = "expiresAt_ttl";
/// Name of the previous TTL index on `sessions.createdAt`, dropped at startup.
const OLD_TTL_INDEX: &str = "createdAt_ttl";
/// ID of the bucket lifecycle rule this backend owns.
const LIFECYCLE_RULE_ID: &str = "sta-retention";

const MILLIS_PER_HOUR: i64 = 60 * 60 * 1000;

/// `from + hours`: when a session registered or uploaded at `from` expires.
pub fn expires_at(from: DateTime, hours: u32) -> DateTime {
    DateTime::from_millis(
        from.timestamp_millis()
            .saturating_add(i64::from(hours) * MILLIS_PER_HOUR),
    )
}

/// Whole days for the bucket lifecycle rule: `hours` rounded up, at least 1.
pub fn lifecycle_days(hours: u32) -> u32 {
    hours.div_ceil(24).max(1)
}

pub async fn ensure(
    db: &mongodb::Database,
    s3: &aws_sdk_s3::Client,
    bucket: &str,
    hours: u32,
) -> Result<()> {
    ensure_ttl_index(db)
        .await
        .context("ensuring the sessions TTL index")?;
    backfill_expires_at(db, hours)
        .await
        .context("setting expiresAt on older sessions")?;
    ensure_lifecycle_rule(s3, bucket, lifecycle_days(hours))
        .await
        .context("ensuring the bucket lifecycle rule")?;
    Ok(())
}

async fn ensure_ttl_index(db: &mongodb::Database) -> Result<()> {
    let sessions = db.collection::<Document>(sessions::COLLECTION);
    let key = doc! { "expiresAt": 1 };

    // The collection already exists: `sessions::ensure_indexes` runs first.
    let existing: Vec<(Option<String>, Document, Option<i64>)> = sessions
        .list_indexes()
        .await?
        .try_collect::<Vec<_>>()
        .await?
        .into_iter()
        .map(|model| {
            let options = model.options.unwrap_or_default();
            let ttl = options.expire_after.map(|d| d.as_secs() as i64);
            (options.name, model.keys, ttl)
        })
        .collect();

    if existing
        .iter()
        .any(|(name, _, _)| name.as_deref() == Some(OLD_TTL_INDEX))
    {
        sessions.drop_index(OLD_TTL_INDEX).await?;
    }

    match existing.iter().find(|(_, keys, _)| keys == &key) {
        None => {
            sessions
                .create_index(
                    IndexModel::builder()
                        .keys(key)
                        .options(
                            IndexOptions::builder()
                                .name(TTL_INDEX.to_string())
                                .expire_after(std::time::Duration::ZERO)
                                .build(),
                        )
                        .build(),
                )
                .await?;
        }
        Some((_, _, Some(0))) => {}
        Some(_) => {
            db.run_command(doc! {
                "collMod": sessions::COLLECTION,
                "index": { "keyPattern": key, "expireAfterSeconds": 0_i64 },
            })
            .await?;
        }
    }
    Ok(())
}

/// Sessions stored before `expiresAt` existed get one from `readyAt`
/// (uploaded) or else `createdAt` (still pending).
async fn backfill_expires_at(db: &mongodb::Database, hours: u32) -> Result<()> {
    let add = i64::from(hours) * MILLIS_PER_HOUR;
    db.collection::<Document>(sessions::COLLECTION)
        .update_many(
            doc! { "expiresAt": { "$exists": false } },
            vec![doc! { "$set": { "expiresAt": {
                "$add": [ { "$ifNull": ["$readyAt", "$createdAt"] }, add ]
            } } }],
        )
        .await?;
    Ok(())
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
    if rules.contains(&ours) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_days_round_hours_up_to_whole_days() {
        assert_eq!(lifecycle_days(72), 3);
        assert_eq!(lifecycle_days(73), 4);
        assert_eq!(lifecycle_days(1), 1);
        assert_eq!(lifecycle_days(0), 1);
    }

    #[test]
    fn expires_at_adds_the_retention_hours() {
        let from = DateTime::from_millis(1_800_000_000_000);
        assert_eq!(
            expires_at(from, 72).timestamp_millis(),
            1_800_000_000_000 + 72 * 3_600_000
        );
    }
}
