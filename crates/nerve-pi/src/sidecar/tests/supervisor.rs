use super::*;
use std::sync::atomic::AtomicUsize;

#[derive(Default)]
struct Host {
    exits: AtomicUsize,
    cancels: AtomicUsize,
    lease: Mutex<Option<tokio::time::Instant>>,
}

impl SidecarHost for Host {
    fn request(&self, method: String, _: Value, _: CancellationToken) -> HostFuture<'_> {
        if method == "seen.cancel" {
            self.cancels.fetch_add(1, Ordering::SeqCst);
        }
        Box::pin(async { Ok(json!({})) })
    }
    fn exited(&self) {
        self.exits.fetch_add(1, Ordering::SeqCst);
    }
    fn lease_age(&self) -> Option<Duration> {
        self.lease.lock().unwrap().map(|since| since.elapsed())
    }
}

fn config(mode: &str) -> SidecarConfig {
    let millis = Duration::from_millis;
    SidecarConfig {
        node: "node".into(),
        script: concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/sidecar/tests/fake-sidecar.mjs"
        )
        .into(),
        env: vec![("FAKE_MODE".into(), mode.into())],
        version: "1.2.3".into(),
        dev_bench: false,
        test_providers: false,
        oauth_refresh: true,
        timeouts: Timeouts {
            ready: Duration::from_secs(20),
            ping_interval: millis(50),
            ping_timeout: millis(200),
            lease_grace: millis(1500),
            restart: [millis(10), millis(10), millis(10)],
            stable: Duration::from_secs(60),
            shutdown: Duration::from_secs(5),
        },
    }
}

async fn pid(sidecar: &Sidecar) -> Value {
    sidecar
        .call("pid", json!({}), CancellationToken::new())
        .await
        .unwrap()
}

#[tokio::test]
async fn restarts_after_a_crash_and_fails_the_running_request() {
    let host = Arc::new(Host::default());
    let sidecar = Sidecar::start(config(""), host.clone());
    let first = pid(&sidecar).await;
    let crashed = sidecar
        .call("crash", json!({}), CancellationToken::new())
        .await;
    assert_eq!(crashed, Err(CallError::RuntimeExited));
    for _ in 0..200 {
        if host.exits.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // The next request waits for the new process.
    let mut second = sidecar
        .call("pid", json!({}), CancellationToken::new())
        .await;
    while second == Err(CallError::RuntimeExited) {
        second = sidecar
            .call("pid", json!({}), CancellationToken::new())
            .await;
    }
    assert_ne!(second.unwrap(), first);
    sidecar.shutdown().await;
    assert_eq!(host.exits.load(Ordering::SeqCst), 2);
    let after = sidecar
        .call("pid", json!({}), CancellationToken::new())
        .await;
    assert_eq!(after, Err(CallError::RuntimeExited));
}

#[tokio::test]
async fn cancel_ends_the_events_of_a_provider_that_hangs() {
    let sidecar = Sidecar::start(config(""), Arc::new(Host::default()));
    let cancel = CancellationToken::new();
    let call = sidecar
        .stream("hang", json!({}), cancel.clone())
        .await
        .unwrap();
    let events = call.events();
    let drained = async {
        cancel.cancel();
        while events.next().await.is_some() {}
        call.result().await
    };
    let ended = tokio::time::timeout(Duration::from_secs(5), drained).await;
    assert_eq!(ended.expect("ended"), Err(CallError::Cancelled));
    sidecar.shutdown().await;
}

#[tokio::test]
async fn cancel_ends_locally_and_reaches_the_sidecar() {
    let host = Arc::new(Host::default());
    let sidecar = Sidecar::start(config(""), host.clone());
    let cancel = CancellationToken::new();
    let call = sidecar
        .stream("hang", json!({}), cancel.clone())
        .await
        .unwrap();
    let events = call.events();
    cancel.cancel();
    assert_eq!(call.result().await, Err(CallError::Cancelled));
    assert_eq!(events.next().await, None);
    for _ in 0..200 {
        if host.cancels.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(host.cancels.load(Ordering::SeqCst), 1);
    sidecar.shutdown().await;
}

#[tokio::test]
async fn a_slow_reader_gets_merged_deltas() {
    let sidecar = Sidecar::start(config(""), Arc::new(Host::default()));
    let call = sidecar
        .stream("flood", json!({}), CancellationToken::new())
        .await
        .unwrap();
    let events = call.events();
    call.result().await.unwrap();
    let mut count = 0;
    let mut text = String::new();
    while let Some(StreamEvent::TextDelta { delta, .. }) = events.next().await {
        count += 1;
        text.push_str(&delta);
    }
    assert_eq!(text, "x".repeat(500));
    assert_eq!(count, MERGE_ABOVE + 1);
    sidecar.shutdown().await;
}

#[tokio::test]
async fn a_deaf_sidecar_is_killed_but_not_while_a_young_lease_is_held() {
    let host = Arc::new(Host::default());
    let start = tokio::time::Instant::now();
    *host.lease.lock().unwrap() = Some(start);
    let sidecar = Sidecar::start(config("deaf"), host.clone());
    let lost = sidecar
        .call("hang", json!({}), CancellationToken::new())
        .await;
    assert_eq!(lost, Err(CallError::RuntimeExited));
    assert!(start.elapsed() >= Duration::from_millis(1500));
    sidecar.shutdown().await;
}

#[tokio::test]
async fn a_missing_node_or_another_version_is_unavailable() {
    let mut missing = config("");
    missing.node = "/nonexistent/node".into();
    for config in [missing, config("old")] {
        let sidecar = Sidecar::start(config, Arc::new(Host::default()));
        let error = sidecar.hello().await.unwrap_err();
        assert_eq!(error.code(), Some("MODEL_RUNTIME_UNAVAILABLE"));
        assert!(error.to_string().contains("NERVE_NODE"), "{error}");
        sidecar.shutdown().await;
    }
}

/// The real bundle, built from the checkout, answers this client.
#[tokio::test]
async fn talks_to_the_real_sidecar() {
    let out = tempfile::tempdir().unwrap();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let built = std::process::Command::new("node")
        .arg(format!("{root}/crates/nerve-pi/sidecar/build.mjs"))
        .arg(out.path())
        .status()
        .unwrap();
    assert!(built.success(), "building the sidecar needs `pnpm install`");
    let manifest = std::fs::read_to_string(format!("{root}/package.json")).unwrap();
    let manifest: Value = serde_json::from_str(&manifest).unwrap();
    let mut config = config("");
    config.script = out.path().join("main.js");
    config.version = manifest["version"].as_str().unwrap().to_owned();
    config.timeouts = Timeouts::default();
    let sidecar = Sidecar::start(config, Arc::new(Host::default()));
    assert_eq!(sidecar.hello().await.unwrap().protocol, PROTOCOL_VERSION);
    let classified = sidecar
        .call(
            "errors.classify",
            json!({ "message": "503" }),
            CancellationToken::new(),
        )
        .await;
    assert_eq!(classified, Ok(json!({ "retryable": true })));
    let audio = Binary::new(["p", "audio"], vec![1, 2, 3]);
    let refused = sidecar
        .call_with_binaries(
            "chatgpt.transcribe",
            json!({
                "url": "http://127.0.0.1:1/transcribe", "accessToken": "t", "accountId": "a",
                "fields": [], "fileName": "a.wav", "mimeType": "audio/wav", "audio": null,
            }),
            &[audio],
            CancellationToken::new(),
        )
        .await;
    assert!(
        matches!(&refused, Err(CallError::Remote(error)) if error.code == crate::sidecar::protocol::ErrorCode::Provider),
        "{refused:?}"
    );
    sidecar.shutdown().await;
}
