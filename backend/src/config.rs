//! Runtime configuration, read from environment variables.
//! See `.env.example` at the repository root for the documented list.

use std::{env, net::SocketAddr};

use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct Config {
    /// `BIND_ADDR` — address the HTTP server listens on (the VPN interface in production).
    pub bind_addr: SocketAddr,
    /// `SITE_DOMAIN` — public domain served by Caddy (used to build download links).
    pub site_domain: String,
    /// `TD_BASE_URL` — TouchDesigner's base URL on the VPN.
    pub td_base_url: String,
    /// `MONGODB_URI`, `MONGODB_DB`
    pub mongo_uri: String,
    pub mongo_db: String,
    /// `S3_ENDPOINT`, `S3_REGION`, `S3_ACCESS_KEY`, `S3_SECRET_KEY`, `S3_BUCKET` (MinIO)
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_access_key: String,
    pub s3_secret_key: String,
    pub s3_bucket: String,
    /// `MAX_SESSION_BYTES` (default 2 GiB), `MAX_SESSION_FILES` (default 50)
    pub max_session_bytes: u64,
    pub max_session_files: u32,
    /// `RETENTION_DAYS` (default 30)
    pub retention_days: u32,
}

impl Config {
    pub fn from_env() -> Result<Config> {
        Ok(Config {
            bind_addr: parse("BIND_ADDR", "0.0.0.0:8080")?,
            site_domain: required("SITE_DOMAIN")?,
            td_base_url: required("TD_BASE_URL")?,
            mongo_uri: required("MONGODB_URI")?,
            mongo_db: optional("MONGODB_DB", "sta"),
            s3_endpoint: required("S3_ENDPOINT")?,
            s3_region: optional("S3_REGION", "us-east-1"),
            s3_access_key: required("S3_ACCESS_KEY")?,
            s3_secret_key: required("S3_SECRET_KEY")?,
            s3_bucket: optional("S3_BUCKET", "sta-files"),
            max_session_bytes: parse("MAX_SESSION_BYTES", "2147483648")?,
            max_session_files: parse("MAX_SESSION_FILES", "50")?,
            retention_days: parse("RETENTION_DAYS", "30")?,
        })
    }
}

fn required(name: &str) -> Result<String> {
    env::var(name).with_context(|| format!("missing required environment variable {name}"))
}

fn optional(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_string())
}

fn parse<T>(name: &str, default: &str) -> Result<T>
where
    T: std::str::FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    optional(name, default)
        .parse()
        .with_context(|| format!("invalid value for environment variable {name}"))
}
