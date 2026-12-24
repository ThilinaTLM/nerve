//! The real sidecar bundle and a fake token server, for the tests that need both.

use crate::sidecar::{SidecarConfig, Timeouts};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A configuration running the bundle built from the checkout into the returned directory.
pub(crate) fn real_sidecar() -> (tempfile::TempDir, SidecarConfig) {
    let out = tempfile::tempdir().unwrap();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let built = std::process::Command::new("node")
        .arg(format!("{root}/js/pi-sidecar/build.mjs"))
        .arg(out.path())
        .status()
        .unwrap();
    assert!(built.success(), "building the sidecar needs `pnpm install`");
    let manifest = std::fs::read_to_string(format!("{root}/package.json")).unwrap();
    let manifest: Value = serde_json::from_str(&manifest).unwrap();
    let config = SidecarConfig {
        node: "node".into(),
        script: out.path().join("main.js"),
        env: Vec::new(),
        version: manifest["version"].as_str().unwrap().to_owned(),
        dev_bench: false,
        test_providers: false,
        oauth_refresh: true,
        timeouts: Timeouts::default(),
    };
    (out, config)
}

fn complete(request: &[u8]) -> bool {
    let text = String::from_utf8_lossy(request);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    let length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())?
    });
    body.len() >= length.unwrap_or(0)
}

/// Answers every token request with a new pair and counts them. `NERVE_TEST_OAUTH_URL`
/// points the `nerve-test-oauth` provider at it.
pub(crate) async fn token_server() -> (String, Arc<AtomicUsize>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(AtomicUsize::new(0));
    let seen = requests.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            while !complete(&request) {
                match socket.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(read) => request.extend_from_slice(&chunk[..read]),
                }
            }
            let number = seen.fetch_add(1, Ordering::SeqCst) + 1;
            let body = json!({ "access_token": format!("access-{number}"),
                "refresh_token": format!("refresh-{number}"), "expires_in": 3600 })
            .to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    (url, requests)
}
