use super::*;
use crate::test_support::fake_service;
use serde_json::{Value, json};
use std::sync::atomic::AtomicUsize;

struct Signed;

impl UsageCredentials for Signed {
    fn signed_in<'a>(&'a self, provider: &'a str) -> PortFuture<'a, Option<bool>> {
        Box::pin(async move { Some(provider != "github-copilot") })
    }
    fn token<'a>(&'a self, _: &'a str) -> PortFuture<'a, Option<String>> {
        Box::pin(async { Some("token".to_owned()) })
    }
    fn copilot<'a>(&'a self) -> PortFuture<'a, Option<CopilotToken>> {
        Box::pin(async { None })
    }
}

#[derive(Default)]
struct Count(AtomicUsize);

impl Notices for Count {
    fn publish<'a>(&'a self, _: &'a str, _: Value) -> PortFuture<'a, ()> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {})
    }
}

#[tokio::test]
async fn asks_once_keeps_the_files_and_backs_off_after_a_failure() {
    let requests = Arc::new(AtomicUsize::new(0));
    let seen = requests.clone();
    let base = fake_service(move |hit| {
        seen.fetch_add(1, Ordering::SeqCst);
        match hit.path.as_str() {
            "/a" => (200, json!({ "five_hour": { "utilization": 1 } })),
            _ => (500, json!({})),
        }
    })
    .await;
    let directory = tempfile::tempdir().unwrap();
    let endpoints = Endpoints {
        anthropic: format!("{base}/a"),
        codex: format!("{base}/c"),
        copilot: None,
    };
    let notices = Arc::new(Count::default());
    let service = |endpoints: Endpoints| {
        UsageService::new(
            directory.path(),
            Arc::new(Signed),
            notices.clone(),
            endpoints,
        )
    };
    let first = service(endpoints.clone());
    assert!(first.snapshots(false).await.is_empty());
    let found = first.snapshots(true).await;
    assert_eq!(found.len(), 1);
    assert_eq!(first.snapshots(true).await, found);
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    assert_eq!(notices.0.load(Ordering::SeqCst), 1);
    assert!(directory.path().join("anthropic-usage.json").exists());
    assert!(directory.path().join("codex-usage.lock").exists());
    // A second process reads the cache file and honors the lock.
    let second = service(endpoints);
    assert_eq!(second.snapshots(true).await, found);
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    second.stop().await;
}

/// `subscription-usage-service.test.ts`.
#[derive(Default)]
struct Held {
    asked: AtomicUsize,
    release: tokio::sync::Notify,
}

impl UsageCredentials for Held {
    fn signed_in<'a>(&'a self, provider: &'a str) -> PortFuture<'a, Option<bool>> {
        Box::pin(async move { Some(provider == "anthropic") })
    }
    fn token<'a>(&'a self, _: &'a str) -> PortFuture<'a, Option<String>> {
        Box::pin(async {
            self.asked.fetch_add(1, Ordering::SeqCst);
            self.release.notified().await;
            None
        })
    }
    fn copilot<'a>(&'a self) -> PortFuture<'a, Option<CopilotToken>> {
        Box::pin(async { None })
    }
}

#[tokio::test]
async fn stop_waits_for_running_refreshes_and_refuses_later_ones() {
    let directory = tempfile::tempdir().unwrap();
    let held = Arc::new(Held::default());
    let service = Arc::new(UsageService::new(
        directory.path(),
        held.clone(),
        Arc::new(Count::default()),
        Endpoints::default(),
    ));
    let refreshing = service.clone();
    let refresh = tokio::spawn(async move { refreshing.snapshots(true).await });
    while held.asked.load(Ordering::SeqCst) == 0 {
        tokio::task::yield_now().await;
    }
    let stopping = service.clone();
    let stop = tokio::spawn(async move { stopping.stop().await });
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert!(!stop.is_finished());
    held.release.notify_one();
    stop.await.unwrap();
    refresh.await.unwrap();
    service.snapshots(true).await;
    assert_eq!(held.asked.load(Ordering::SeqCst), 1);
}
