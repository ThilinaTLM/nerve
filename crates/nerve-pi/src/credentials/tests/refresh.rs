//! The real sidecar refreshing through the leases, against a fake token server.

use super::*;
use crate::sidecar::{Sidecar, SidecarConfig, Timeouts};
use nerve_storage::secrets::SecretStore;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Answers every token request with a new pair and counts them.
async fn token_server() -> (String, Arc<AtomicUsize>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(AtomicUsize::new(0));
    let seen = requests.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            while !String::from_utf8_lossy(&request).contains("refresh_token\":\"old-refresh\"}") {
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

#[tokio::test]
async fn one_refresh_serves_concurrent_requests_and_none_is_sent_with_refresh_off() {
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
    let (url, requests) = token_server().await;
    let model = json!({ "id": "m", "provider": "nerve-test-oauth",
        "api": "openai-completions", "baseUrl": "http://127.0.0.1:1" });
    let expired = json!({ "type": "oauth", "access": "old-access",
        "refresh": "old-refresh", "expires": 1 });

    for refresh in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let store = Arc::new(CredentialStore::new(SecretStore::new(home.path())));
        let lease = store.lease("nerve-test-oauth").await.unwrap();
        store
            .commit(&lease.id, Some(expired.clone()))
            .await
            .unwrap();
        let host = BridgeHost::new(store.clone(), home.path().join("cache/models.json"));
        let config = SidecarConfig {
            node: "node".into(),
            script: out.path().join("main.js"),
            env: vec![("NERVE_TEST_OAUTH_URL".into(), url.clone())],
            version: manifest["version"].as_str().unwrap().to_owned(),
            dev_bench: false,
            test_providers: true,
            oauth_refresh: refresh,
            timeouts: Timeouts::default(),
        };
        let sidecar = Sidecar::start(config, Arc::new(host));
        let resolve = || {
            let params = json!({ "model": model });
            sidecar.call("auth.resolve", params, CancellationToken::new())
        };
        let (first, second) = tokio::join!(resolve(), resolve());
        if refresh {
            assert_eq!(first.unwrap()["apiKey"], "access-1");
            assert_eq!(second.unwrap()["apiKey"], "access-1");
            let stored = store.read("nerve-test-oauth").await.unwrap().unwrap();
            assert_eq!(stored["refresh"], "refresh-1");
        } else {
            let error = first.unwrap_err();
            assert!(
                matches!(&error, crate::sidecar::CallError::Remote(error) if error.code == ErrorCode::Oauth),
                "{error:?}"
            );
            assert!(second.is_err());
            assert_eq!(
                store.read("nerve-test-oauth").await.unwrap(),
                Some(expired.clone())
            );
        }
        sidecar.shutdown().await;
        assert_eq!(store.oldest_lease(), None);
        assert_eq!(requests.load(Ordering::SeqCst), 1);
    }
}
