//! MinIO (S3-compatible) object storage client.

use anyhow::{Context, Result};
use aws_sdk_s3::{
    Client,
    config::{BehaviorVersion, Credentials, Region},
};

use crate::config::Config;

pub fn client(config: &Config) -> Client {
    let credentials = Credentials::new(
        &config.s3_access_key,
        &config.s3_secret_key,
        None,
        None,
        "sta-config",
    );
    let s3_config = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .endpoint_url(&config.s3_endpoint)
        .region(Region::new(config.s3_region.clone()))
        .credentials_provider(credentials)
        .force_path_style(true)
        .build();
    Client::from_conf(s3_config)
}

/// Creates the bucket if it does not exist yet (idempotent).
pub async fn ensure_bucket(s3: &Client, bucket: &str) -> Result<()> {
    if s3.head_bucket().bucket(bucket).send().await.is_ok() {
        return Ok(());
    }
    match s3.create_bucket().bucket(bucket).send().await {
        Ok(_) => Ok(()),
        Err(err) => {
            let already_ours = err
                .as_service_error()
                .is_some_and(|e| e.is_bucket_already_owned_by_you());
            if already_ours {
                Ok(())
            } else {
                Err(err).with_context(|| format!("creating bucket {bucket}"))
            }
        }
    }
}
