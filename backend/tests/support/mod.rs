//! Seam A harness: runs the real Axum app in-process against throwaway
//! MongoDB and MinIO containers, and talks to it over HTTP.
//!
//! Every container is started with `apparmor=unconfined` because the host
//! (Proxmox LXC) cannot load Docker's default AppArmor profile.

#![allow(dead_code)]

use sta_backend::config::Config;
use testcontainers::{
    ContainerAsync, GenericImage, ImageExt,
    core::{IntoContainerPort, WaitFor},
    runners::AsyncRunner,
};

const MINIO_USER: &str = "minioadmin";
const MINIO_PASSWORD: &str = "minioadmin";

pub struct TestApp {
    pub base_url: String,
    pub client: reqwest::Client,
    pub config: Config,
    _mongo: ContainerAsync<GenericImage>,
    _minio: ContainerAsync<GenericImage>,
}

impl TestApp {
    /// Starts MongoDB + MinIO containers and the app on an ephemeral port.
    pub async fn spawn() -> TestApp {
        Self::spawn_with(|_| {}).await
    }

    /// Like [`TestApp::spawn`], but lets a test tweak the config (e.g. small limits).
    pub async fn spawn_with(tweak: impl FnOnce(&mut Config)) -> TestApp {
        let (mongo, minio) = tokio::join!(start_mongo(), start_minio());

        let mongo_port = mongo
            .get_host_port_ipv4(27017.tcp())
            .await
            .expect("mongo port");
        let minio_port = minio
            .get_host_port_ipv4(9000.tcp())
            .await
            .expect("minio port");

        let mut config = Config {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            site_domain: "sta.test".into(),
            td_base_url: "http://127.0.0.1:1".into(),
            mongo_uri: format!("mongodb://127.0.0.1:{mongo_port}"),
            mongo_db: "sta_test".into(),
            s3_endpoint: format!("http://127.0.0.1:{minio_port}"),
            s3_region: "us-east-1".into(),
            s3_access_key: MINIO_USER.into(),
            s3_secret_key: MINIO_PASSWORD.into(),
            s3_bucket: "sta-test".into(),
            max_session_bytes: 2 * 1024 * 1024 * 1024,
            max_session_files: 50,
            retention_days: 30,
        };
        tweak(&mut config);

        let app = sta_backend::build_app(config.clone())
            .await
            .expect("build app");
        let listener = tokio::net::TcpListener::bind(config.bind_addr)
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        TestApp {
            base_url: format!("http://{addr}"),
            client: reqwest::Client::new(),
            config,
            _mongo: mongo,
            _minio: minio,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    /// Everything MinIO holds under `{uuid}/`: stored object keys, plus
    /// `"(incomplete) {key}"` for unfinished multipart uploads.
    pub async fn stored_keys(&self, uuid: &str) -> Vec<String> {
        let s3 = self.s3();
        let prefix = format!("{uuid}/");
        let listed = s3
            .list_objects_v2()
            .bucket(&self.config.s3_bucket)
            .prefix(&prefix)
            .send()
            .await
            .expect("list objects");
        let mut keys: Vec<String> = listed
            .contents()
            .iter()
            .filter_map(|o| o.key().map(str::to_string))
            .collect();
        let uploads = s3
            .list_multipart_uploads()
            .bucket(&self.config.s3_bucket)
            .prefix(&prefix)
            .send()
            .await
            .expect("list multipart uploads");
        keys.extend(
            uploads
                .uploads()
                .iter()
                .filter_map(|u| u.key().map(|k| format!("(incomplete) {k}"))),
        );
        keys.sort();
        keys
    }

    fn s3(&self) -> aws_sdk_s3::Client {
        let c = &self.config;
        let s3_config = aws_sdk_s3::Config::builder()
            .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
            .endpoint_url(&c.s3_endpoint)
            .region(aws_sdk_s3::config::Region::new(c.s3_region.clone()))
            .credentials_provider(aws_sdk_s3::config::Credentials::new(
                &c.s3_access_key,
                &c.s3_secret_key,
                None,
                None,
                "sta-test",
            ))
            .force_path_style(true)
            .build();
        aws_sdk_s3::Client::from_conf(s3_config)
    }
}

async fn start_mongo() -> ContainerAsync<GenericImage> {
    GenericImage::new("mongo", "7")
        .with_exposed_port(27017.tcp())
        .with_wait_for(WaitFor::message_on_stdout("Waiting for connections"))
        .with_security_opt("apparmor=unconfined")
        .start()
        .await
        .expect("start mongo container")
}

async fn start_minio() -> ContainerAsync<GenericImage> {
    GenericImage::new("minio/minio", "latest")
        .with_exposed_port(9000.tcp())
        .with_wait_for(WaitFor::message_on_stderr("API:"))
        .with_env_var("MINIO_ROOT_USER", MINIO_USER)
        .with_env_var("MINIO_ROOT_PASSWORD", MINIO_PASSWORD)
        .with_cmd(["server", "/data"])
        .with_security_opt("apparmor=unconfined")
        .start()
        .await
        .expect("start minio container")
}
