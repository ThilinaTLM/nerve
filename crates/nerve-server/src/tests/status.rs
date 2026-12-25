use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;

use super::*;

#[tokio::test]
async fn a_release_is_asked_for_once_and_a_failure_is_not_remembered() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let app = Router::new().route(
        "/",
        get(move || {
            let call = seen.fetch_add(1, Ordering::SeqCst);
            async move {
                if call == 0 {
                    return (StatusCode::BAD_GATEWAY, String::new());
                }
                let body = json!({ "tag_name": "v1.2.3",
                    "html_url": "https://example.com/r",
                    "published_at": "2026-01-02T03:04:05Z" });
                (StatusCode::OK, body.to_string())
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let releases = LatestReleases::at(format!("http://{}/", listener.local_addr().unwrap()));
    tokio::spawn(async move { axum::serve(listener, app).await });

    assert!(releases.latest().await.is_err());
    for _ in 0..2 {
        assert_eq!(releases.latest().await.unwrap().version, "1.2.3");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn concurrent_refreshes_ask_once_and_a_bad_payload_is_not_cached() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let app = Router::new().route(
        "/",
        get(move || {
            let call = seen.fetch_add(1, Ordering::SeqCst);
            async move {
                if call == 0 {
                    return r#"{"tag_name":"v1"}"#.to_owned();
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                json!({ "tag_name": "v1.2.3", "html_url": "https://example.com/r",
                    "published_at": "2026-01-02T03:04:05Z" })
                .to_string()
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let releases = LatestReleases::at(format!("http://{}/", listener.local_addr().unwrap()));
    tokio::spawn(async move { axum::serve(listener, app).await });

    assert!(releases.latest().await.is_err());
    let (first, second) = tokio::join!(releases.latest(), releases.latest());
    assert_eq!(first.unwrap(), second.unwrap());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
