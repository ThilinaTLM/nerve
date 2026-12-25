use std::sync::atomic::AtomicUsize;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use super::*;

const RESET: &str = "2026-12-01T00:00:00.000Z";

fn copilot(payload: Value) -> Value {
    serde_json::to_value(parse_copilot(&payload).expect("usage")).expect("json")
}

fn pick(quota: &Value, names: &[&str]) -> Value {
    names.iter().map(|name| quota[*name].clone()).collect()
}

#[test]
fn copilot_token_billing_and_request_billing() {
    let usage = copilot(json!({
        "copilot_plan": "individual", "token_based_billing": true,
        "quota_reset_date_utc": RESET,
        "quota_snapshots": {
            "premium_interactions": {
                "entitlement": "1500", "quota_remaining": 540, "percent_remaining": 36,
                "unlimited": false, "overage_permitted": true, "overage_count": 0,
            },
            "chat": { "unlimited": true, "percent_remaining": 100 },
        },
    }));
    assert_eq!(usage["planType"], "Pro");
    assert_eq!(usage["quotas"].as_array().map(Vec::len), Some(1));
    let credits = &usage["quotas"][0];
    assert_eq!(
        pick(credits, &["id", "usedPercent", "used", "limit", "resetsAt"]),
        json!(["credits", 64, 960, 1500, RESET])
    );
    assert_eq!(credits["overage"], json!({ "permitted": true, "used": 0 }));

    let usage = copilot(json!({
        "copilot_plan": "individual_pro",
        "quota_snapshots": {
            "premium_interactions": {
                "entitlement": "300", "percent_remaining": 50, "unlimited": false,
                "quota_reset_at": 1_796_083_200,
            },
        },
    }));
    assert_eq!(usage["planType"], "Pro+");
    assert_eq!(
        pick(&usage["quotas"][0], &["label", "used", "resetsAt"]),
        json!(["Premium requests", 150, "2026-12-01T00:00:00.000Z"])
    );
}

#[test]
fn copilot_pooled_seats_free_plans_and_hosts() {
    let usage = copilot(json!({
        "copilot_plan": "enterprise", "token_based_billing": true,
        "quota_snapshots": { "premium_interactions": {
            "unlimited": true, "percent_remaining": 100, "credits_used": 342.5, "has_quota": false,
        } },
    }));
    assert_eq!(
        pick(
            &usage["quotas"][0],
            &["usedPercent", "unlimited", "used", "exhausted"]
        ),
        json!([null, true, 342.5, true])
    );

    let usage = copilot(json!({
        "access_type_sku": "free_limited_copilot", "token_based_billing": true,
        "quota_snapshots": {
            "premium_interactions": { "entitlement": "0", "percent_remaining": 0, "unlimited": false },
            "chat": { "entitlement": "50", "quota_remaining": 20, "percent_remaining": 40, "unlimited": false },
        },
    }));
    assert_eq!(usage["planType"], "Free");
    assert_eq!(
        pick(&usage["quotas"][0], &["id", "used", "limit"]),
        json!(["credits", 30, 50])
    );

    let usage = copilot(json!({
        "limited_user_reset_date": "2026-12-01",
        "monthly_quotas": { "chat": 50 }, "limited_user_quotas": { "chat": 12 },
    }));
    assert_eq!(
        pick(&usage["quotas"][0], &["id", "used", "usedPercent"]),
        json!(["chat", 38, 76])
    );
    assert!(parse_copilot(&json!({ "copilot_plan": "individual" })).is_none());

    assert_eq!(copilot_api_host(None), "api.github.com");
    assert_eq!(copilot_api_host(Some("github.com")), "api.github.com");
    assert_eq!(copilot_api_host(Some("acme.ghe.com")), "api.acme.ghe.com");
    assert_eq!(
        copilot_api_host(Some("https://acme.ghe.com/")),
        "api.acme.ghe.com"
    );
}

#[test]
fn codex_windows_are_told_apart_by_length() {
    let usage = parse_codex(
        &json!({ "plan_type": "plus", "rate_limit": {
            "primary_window": { "used_percent": 10, "limit_window_seconds": 604_800, "reset_at": 2000 },
            "secondary_window": { "used_percent": 20, "window_minutes": 300 },
        } }),
        1_000_000,
    )
    .expect("usage");
    let usage = serde_json::to_value(usage).expect("json");
    assert_eq!(
        pick(&usage["quotas"][0], &["id", "usedPercent"]),
        json!(["session", 20])
    );
    assert_eq!(
        pick(
            &usage["quotas"][1],
            &["id", "resetAfterSeconds", "windowMinutes"]
        ),
        json!(["weekly", 1000, 10080])
    );
}

struct SignedIn;

#[async_trait]
impl UsageAuth for SignedIn {
    async fn oauth(&self, provider: &str) -> Option<OauthCredential> {
        (provider == "anthropic").then_some(OauthCredential {
            refresh: None,
            enterprise_url: None,
        })
    }
    async fn api_key(&self, _provider: &str) -> Option<String> {
        Some("token".to_owned())
    }
}

#[derive(Default)]
struct Published(AtomicUsize);

impl Notices for Published {
    fn publish(&self, _kind: &str, _data: Value) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn publish_ephemeral(&self, kind: &str, data: Value) {
        self.publish(kind, data);
    }
}

#[tokio::test]
async fn stop_waits_for_the_running_refresh_and_rejects_later_ones() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let endpoints = UsageEndpoints {
        anthropic: format!("http://{}/usage", listener.local_addr().expect("address")),
        ..Default::default()
    };
    let requests = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(Semaphore::new(0));
    let (seen, wait) = (requests.clone(), gate.clone());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ = stream.read(&mut [0; 4096]).await;
            seen.fetch_add(1, Ordering::SeqCst);
            wait.acquire().await.expect("permit").forget();
            let body = r#"{"five_hour":{"utilization":12}}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    let cache = tempfile::tempdir().expect("temp dir");
    let published = Arc::new(Published::default());
    let service = SubscriptionUsageService::new(
        Arc::new(SignedIn),
        published.clone(),
        cache.path().to_owned(),
        endpoints.clone(),
    );
    let refreshing = service.clone();
    let refresh = tokio::spawn(async move { refreshing.snapshots(true).await });
    while requests.load(Ordering::SeqCst) == 0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let stopping = service.clone();
    let stopped = tokio::spawn(async move { stopping.stop().await });
    tokio::time::sleep(Duration::from_millis(5)).await;
    assert!(!stopped.is_finished());
    gate.add_permits(1);
    stopped.await.expect("stopped");
    assert_eq!(refresh.await.expect("refresh").len(), 1);
    assert_eq!(published.0.load(Ordering::SeqCst), 1);
    service.snapshots(true).await;
    assert_eq!(requests.load(Ordering::SeqCst), 1);

    // Another process reads the persisted snapshot instead of asking again.
    let other = SubscriptionUsageService::new(
        Arc::new(SignedIn),
        published,
        cache.path().to_owned(),
        endpoints,
    );
    assert_eq!(other.snapshots(true).await.len(), 1);
    assert_eq!(requests.load(Ordering::SeqCst), 1);
}
