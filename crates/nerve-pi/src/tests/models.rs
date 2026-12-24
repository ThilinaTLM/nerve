use super::*;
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
