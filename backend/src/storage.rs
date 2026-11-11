//! MinIO (S3-compatible) object storage client.

use anyhow::{Context, Result};
use aws_sdk_s3::{
    Client,
    config::{BehaviorVersion, Credentials, Region},
    primitives::ByteStream,
    types::{CompletedMultipartUpload, CompletedPart},
};
use bytes::{Bytes, BytesMut};
use futures_util::{Stream, StreamExt};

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

/// Size of each S3 multipart part (S3 requires >= 5 MiB for all but the last).
/// This is also the most of any one file the backend holds in memory at once.
const PART_SIZE: usize = 8 * 1024 * 1024;

/// Streams `body` into `bucket/key` and returns the number of bytes stored.
///
/// Small bodies (under one part) are sent with a single `PutObject`; larger
/// ones use an S3 multipart upload, so memory use stays bounded by
/// [`PART_SIZE`] whatever the file size. A failed multipart upload is aborted.
pub async fn put_streamed<S, E>(
    s3: &Client,
    bucket: &str,
    key: &str,
    content_type: &str,
    body: S,
) -> Result<u64>
where
    S: Stream<Item = std::result::Result<Bytes, E>>,
    E: std::error::Error + Send + Sync + 'static,
{
    let mut upload = StreamedUpload {
        s3,
        bucket,
        key,
        upload_id: None,
        parts: Vec::new(),
    };
    match upload.run(content_type, body).await {
        Ok(size) => Ok(size),
        Err(err) => {
            upload.abort().await;
            Err(err)
        }
    }
}

struct StreamedUpload<'a> {
    s3: &'a Client,
    bucket: &'a str,
    key: &'a str,
    upload_id: Option<String>,
    parts: Vec<CompletedPart>,
}

impl StreamedUpload<'_> {
    async fn run<S, E>(&mut self, content_type: &str, body: S) -> Result<u64>
    where
        S: Stream<Item = std::result::Result<Bytes, E>>,
        E: std::error::Error + Send + Sync + 'static,
    {
        let mut body = std::pin::pin!(body);
        let mut buf = BytesMut::with_capacity(PART_SIZE);
        let mut size: u64 = 0;

        while let Some(chunk) = body.next().await {
            let chunk = chunk.context("reading upload body")?;
            size += chunk.len() as u64;
            buf.extend_from_slice(&chunk);
            while buf.len() >= PART_SIZE {
                let part = buf.split_to(PART_SIZE).freeze();
                self.send_part(content_type, part).await?;
            }
        }

        if self.upload_id.is_none() {
            self.s3
                .put_object()
                .bucket(self.bucket)
                .key(self.key)
                .content_type(content_type)
                .body(ByteStream::from(buf.freeze()))
                .send()
                .await
                .with_context(|| format!("storing {}", self.key))?;
            return Ok(size);
        }

        if !buf.is_empty() {
            self.send_part(content_type, buf.freeze()).await?;
        }
        self.s3
            .complete_multipart_upload()
            .bucket(self.bucket)
            .key(self.key)
            .upload_id(self.upload_id.as_deref().unwrap_or_default())
            .multipart_upload(
                CompletedMultipartUpload::builder()
                    .set_parts(Some(self.parts.clone()))
                    .build(),
            )
            .send()
            .await
            .with_context(|| format!("completing upload of {}", self.key))?;
        Ok(size)
    }

    async fn send_part(&mut self, content_type: &str, part: Bytes) -> Result<()> {
        let upload_id = match &self.upload_id {
            Some(id) => id.clone(),
            None => {
                let created = self
                    .s3
                    .create_multipart_upload()
                    .bucket(self.bucket)
                    .key(self.key)
                    .content_type(content_type)
                    .send()
                    .await
                    .with_context(|| format!("starting upload of {}", self.key))?;
                let id = created
                    .upload_id()
                    .context("multipart upload without id")?
                    .to_string();
                self.upload_id = Some(id.clone());
                id
            }
        };
        let part_number = self.parts.len() as i32 + 1;
        let sent = self
            .s3
            .upload_part()
            .bucket(self.bucket)
            .key(self.key)
            .upload_id(upload_id)
            .part_number(part_number)
            .body(ByteStream::from(part))
            .send()
            .await
            .with_context(|| format!("uploading part {part_number} of {}", self.key))?;
        self.parts.push(
            CompletedPart::builder()
                .part_number(part_number)
                .set_e_tag(sent.e_tag().map(str::to_string))
                .build(),
        );
        Ok(())
    }

    async fn abort(&self) {
        let Some(upload_id) = &self.upload_id else {
            return;
        };
        if let Err(err) = self
            .s3
            .abort_multipart_upload()
            .bucket(self.bucket)
            .key(self.key)
            .upload_id(upload_id)
            .send()
            .await
        {
            tracing::warn!("failed to abort multipart upload of {}: {err}", self.key);
        }
    }
}

/// Deletes `keys` from `bucket` (missing keys are not an error), and aborts any
/// unfinished multipart upload to them. Failures are logged, not returned:
/// this is best-effort cleanup after a failed request.
pub async fn delete_all(s3: &Client, bucket: &str, keys: &[String]) {
    for key in keys {
        if let Err(err) = s3.delete_object().bucket(bucket).key(key).send().await {
            tracing::warn!("failed to delete {key}: {err}");
        }
        let uploads = match s3
            .list_multipart_uploads()
            .bucket(bucket)
            .prefix(key)
            .send()
            .await
        {
            Ok(listed) => listed.uploads().to_vec(),
            Err(err) => {
                tracing::warn!("failed to list unfinished uploads of {key}: {err}");
                continue;
            }
        };
        for upload in uploads.iter().filter(|u| u.key() == Some(key.as_str())) {
            if let Err(err) = s3
                .abort_multipart_upload()
                .bucket(bucket)
                .key(key)
                .upload_id(upload.upload_id().unwrap_or_default())
                .send()
                .await
            {
                tracing::warn!("failed to abort unfinished upload of {key}: {err}");
            }
        }
    }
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
