use super::*;
use crate::catalog::Snapshot;
use crate::ports::PortFuture;
use crate::sidecar::protocol::StreamEvent;
use crate::sidecar::{HostFuture, SidecarHost};

struct Host;

impl SidecarHost for Host {
    fn request(&self, _: String, _: Value, _: CancellationToken) -> HostFuture<'_> {
        Box::pin(async { Ok(json!({})) })
    }
}

struct Keys;

impl HeaderSecrets for Keys {
    fn get<'a>(&'a self, _: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async { Ok(None) })
    }
}

impl ProviderKeys for Keys {
    fn stored<'a>(&'a self, _: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async { Ok(Some("stored".to_owned())) })
    }
}

/// Catalog, resolution and a stream against the real bundle, built from the checkout.
#[tokio::test]
async fn resolves_and_streams_through_the_real_sidecar() {
    let (_bundle, config) = crate::test_support::real_sidecar();
    let sidecar = Arc::new(Sidecar::start(config, Arc::new(Host)));
    let models = Models::new(
        sidecar.clone(),
        Arc::default(),
        Arc::new(Keys),
        Arc::new(Keys),
    );
    models.load_catalog().await.unwrap();
    assert!(models.catalog().snapshot().is_builtin_provider("anthropic"));

    let providers = json!({
        "providers": [{ "id": "local", "api": "openai-completions", "baseUrl": "http://l" }],
        "models": [{ "provider": "local", "modelId": "m", "name": "M", "reasoning": false }],
    });
    let local = models
        .resolve("local", "m", &providers, false)
        .await
        .unwrap();
    assert_eq!(local.auth.unwrap().api_key.as_deref(), Some("stored"));
    let missing = models.resolve("local", "gone", &providers, false).await;
    assert_eq!(
        missing.unwrap_err().to_string(),
        "Model unavailable: local/gone"
    );

    let faux = models
        .resolve("nerve-faux", "faux-fast", &providers, false)
        .await
        .unwrap();
    assert!(faux.auth.is_none());
    let context = json!({ "messages": [{ "role": "user", "content": "ping", "timestamp": 1 }] });
    let stream = models
        .stream(
            &faux.model,
            &context,
            &StreamOptions::default(),
            false,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let events = stream.events();
    let mut text = String::new();
    while let Some(event) = events.next().await {
        if let StreamEvent::TextDelta { delta, .. } = event {
            text.push_str(&delta);
        }
    }
    let result = stream.result().await.unwrap();
    assert!(
        text.contains("received your prompt: \u{201c}ping\u{201d}"),
        "{text}"
    );
    assert_eq!(result.message["stopReason"], "stop");
    assert!(!result.classification.retryable);
    assert!(models.retryable("503").await.unwrap());
    sidecar.shutdown().await;
}

/// Cases of `core-host/model.adapter.test.ts`.
struct Header(std::sync::atomic::AtomicBool);

impl HeaderSecrets for Header {
    fn get<'a>(&'a self, name: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async move {
            assert_eq!(name, "captured-header");
            let available = self.0.load(std::sync::atomic::Ordering::SeqCst);
            Ok(available.then(|| "resolved-secret".to_owned()))
        })
    }
}

fn captured_configuration() -> Value {
    json!({
        "providers": [{ "id": "captured-provider", "api": "openai-completions",
            "baseUrl": "https://original.example/v1",
            "headers": { "Authorization": { "credential": "captured-header" } } }],
        "models": [{ "provider": "captured-provider", "modelId": "model",
            "name": "Captured model", "reasoning": false, "input": ["text"],
            "contextWindow": 10000, "maxTokens": 1000 }],
    })
}

#[tokio::test]
async fn a_captured_configuration_resolves_current_secrets_and_keeps_its_endpoint() {
    let secrets = Arc::new(Header(true.into()));
    let sidecar = Arc::new(Sidecar::start(
        crate::test_support::fake_sidecar(),
        Arc::new(Host),
    ));
    let models = Models::new(
        sidecar.clone(),
        Arc::default(),
        secrets.clone(),
        Arc::new(Keys),
    );
    let configuration = captured_configuration();
    let resolved = models
        .resolve("captured-provider", "model", &configuration, true)
        .await
        .unwrap();
    assert_eq!(resolved.auth.unwrap().api_key.as_deref(), Some("stored"));
    assert_eq!(resolved.model["baseUrl"], "https://original.example/v1");
    assert_eq!(
        resolved.model["headers"]["Authorization"],
        "resolved-secret"
    );
    assert_eq!(configuration, captured_configuration());
    secrets.0.store(false, std::sync::atomic::Ordering::SeqCst);
    let error = models
        .resolve("captured-provider", "model", &configuration, true)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("credential unavailable"),
        "{error}"
    );
    sidecar.shutdown().await;
}

#[tokio::test]
async fn an_authenticated_endpoint_is_local_to_the_request() {
    let sidecar = Arc::new(Sidecar::start(
        crate::test_support::fake_sidecar(),
        Arc::new(Host),
    ));
    let catalog = Arc::new(Catalog::default());
    let model = |id: &str| {
        json!({ "id": id, "name": id, "api": "openai-completions",
            "provider": "github-copilot", "baseUrl": "https://original.example/v1" })
    };
    catalog.publish(Snapshot::parse(&json!({
        "providers": [{ "id": "github-copilot" }],
        "models": [model("enterprise"), model("none"), model("key"), model("empty")],
    })));
    let models = Models::new(sidecar.clone(), catalog, Arc::new(Keys), Arc::new(Keys));
    let resolve = |id| models.resolve("github-copilot", id, &Value::Null, false);

    let registered = resolve("none").await.unwrap().model;
    let resolved = resolve("enterprise").await.unwrap();
    assert_eq!(
        resolved.model["baseUrl"],
        "https://api.enterprise.githubcopilot.com"
    );
    let auth = resolved.auth.unwrap();
    assert_eq!(auth.api_key.as_deref(), Some("test-key"));
    assert_eq!(auth.headers.unwrap()["X-Test-Auth"], "test-header");
    for id in ["none", "key", "empty"] {
        let next = resolve(id).await.unwrap();
        assert_eq!(next.model["baseUrl"], "https://original.example/v1", "{id}");
    }
    assert_eq!(resolve("none").await.unwrap().model, registered);
    sidecar.shutdown().await;
}
