//! Seam A: a large upload is streamed, not buffered.
//!
//! Lives in its own test binary (= its own process) so the peak-RSS check
//! isn't disturbed by other tests running in parallel threads.

mod support;

use bytes::Bytes;
use reqwest::{
    Body,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use support::TestApp;

const UUID: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";
const MIB: usize = 1024 * 1024;
const FILE_MIB: usize = 160;

/// Peak resident set size of this process (`VmHWM`), in bytes.
fn peak_rss() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    let kb: usize = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kb * 1024
}

#[tokio::test]
async fn a_160_mib_video_uploads_without_buffering_the_whole_file() {
    let app = TestApp::spawn().await;
    let res = app
        .client
        .post(app.url("/api/kiosk/sessions"))
        .json(&json!({ "uuid": UUID, "fullName": "Sara Ahmed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);

    // Reset the peak-RSS counter where the kernel allows it; otherwise the
    // baseline below still bounds the growth.
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let before = peak_rss();

    // The client generates the body on the fly, 1 MiB at a time.
    let chunks = futures_util::stream::iter(
        (0..FILE_MIB).map(|i| Ok::<_, std::io::Error>(Bytes::from(vec![i as u8; MIB]))),
    );
    let video = Part::stream(Body::wrap_stream(chunks))
        .file_name("big.mp4")
        .mime_str("video/mp4")
        .unwrap();
    let form = Form::new()
        .text("fullName", "Sara Ahmed")
        .part("files", video);
    let res = app
        .client
        .post(app.url(&format!("/sessions/{UUID}/files")))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(
        body["files"],
        json!([{ "name": "big.mp4", "contentType": "video/mp4", "size": FILE_MIB * MIB }])
    );

    let growth = peak_rss().saturating_sub(before);
    assert!(
        growth < 64 * MIB,
        "peak memory grew by {} MiB while uploading a {FILE_MIB} MiB file",
        growth / MIB
    );

    let res = app
        .client
        .get(app.url(&format!("/api/kiosk/sessions/{UUID}")))
        .send()
        .await
        .unwrap();
    assert_eq!(res.json::<Value>().await.unwrap()["status"], "ready");
}
