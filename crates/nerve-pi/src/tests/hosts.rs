use super::*;
use crate::ports::{HeaderSecrets, ProviderKeys, SecretError};
use crate::sidecar::{HostFuture, Sidecar, SidecarHost};
use std::sync::Mutex;

struct Fixed(Value);

impl CurrentProviders for Fixed {
    fn providers(&self) -> PortFuture<'_, Value> {
        Box::pin(async { self.0.clone() })
    }
}

struct Key;

impl ProviderKeys for Key {
    fn stored<'a>(&'a self, _: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async { Ok(Some("key".to_owned())) })
    }
}

struct Host;

impl SidecarHost for Host {
    fn request(&self, _: String, _: Value, _: CancellationToken) -> HostFuture<'_> {
        Box::pin(async { Ok(json!({})) })
    }
}

struct Nothing;

impl HeaderSecrets for Nothing {
    fn get<'a>(&'a self, _: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async { Ok(None) })
    }
}

impl ProviderKeys for Nothing {
    fn stored<'a>(&'a self, _: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async { Ok(None) })
    }
}

impl CurrentProviders for Nothing {
    fn providers(&self) -> PortFuture<'_, Value> {
        Box::pin(async { json!({}) })
    }
}

#[tokio::test]
async fn a_text_call_streams_and_an_unknown_model_is_denied() {
    let (_bundle, config) = crate::test_support::real_sidecar();
    let sidecar = Arc::new(Sidecar::start(config, Arc::new(Host)));
    let models = Models::new(
        sidecar.clone(),
        Arc::default(),
        Arc::new(Nothing),
        Arc::new(Nothing),
    );
    models.load_catalog().await.unwrap();
    let images = Arc::new(ImagePreparer::default());
    let hosts = ModelHosts::new(models, Arc::new(Nothing), images);
    let seen = Mutex::new(String::new());
    let on_delta = |_: &'static str, delta: &str| seen.lock().unwrap().push_str(delta);
    let request = |model_id: &str| TextRequest {
        model: HostModel {
            provider: "nerve-faux".into(),
            model_id: model_id.into(),
            reasoning_level: Some("high".into()),
        },
        system: None,
        prompt: "ping".into(),
        max_tokens: None,
        on_delta: Some(&on_delta),
        cancel: CancellationToken::new(),
    };
    let answer = hosts.complete(request("faux-fast")).await.unwrap();
    assert_eq!(answer.model, "nerve-faux/faux-fast");
    assert!(answer.text.contains("ping"), "{}", answer.text);
    assert_eq!(seen.lock().unwrap().trim(), answer.text);
    let refused = hosts.complete(request("gone")).await.unwrap_err();
    assert_eq!(refused.message, "No usable text model is selected.");
    sidecar.shutdown().await;
}

#[test]
fn images_are_recognized_by_content() {
    assert_eq!(image_mime_type(b"GIF89a"), Some("image/gif"));
    assert_eq!(image_mime_type(b"RIFF0000WEBP"), Some("image/webp"));
    assert_eq!(image_mime_type(b"<svg>"), None);
}

/// Port of `harness/test/models/image-explanation.test.ts`. A progress callback cannot
/// fail here, so the case of a throwing subscriber has no counterpart.
#[tokio::test]
async fn an_explanation_streams_thinking_and_text_apart_and_returns_the_text() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    let url = crate::test_support::fake_server("text/event-stream", move |hit| {
        seen.lock().unwrap().push(hit.body.clone());
        let chunk = |delta: Value, stop: Value| {
            let choice = json!({ "index": 0, "delta": delta, "finish_reason": stop });
            format!("data: {}\n\n", json!({ "id": "c", "choices": [choice] }))
        };
        let body = [
            chunk(json!({ "reasoning_content": "Inspecting image details." }), Value::Null),
            chunk(json!({ "content": "## Result\n\nA settings screen." }), Value::Null),
            chunk(json!({}), json!("stop")),
            "data: [DONE]\n\n".to_owned(),
        ];
        (200, body.concat())
    })
    .await;
    let (_bundle, config) = crate::test_support::real_sidecar();
    let sidecar = Arc::new(Sidecar::start(config, Arc::new(Host)));
    let models = Models::new(
        sidecar.clone(),
        Arc::default(),
        Arc::new(Nothing),
        Arc::new(Key),
    );
    models.load_catalog().await.unwrap();
    let providers = json!({
        "providers": [{ "id": "local", "api": "openai-completions", "baseUrl": url }],
        "models": [{ "provider": "local", "modelId": "vision", "name": "Vision",
            "reasoning": true, "supportedThinkingLevels": ["off", "high"],
            "input": ["text", "image"], "contextWindow": 1000, "maxTokens": 100,
            "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 } }],
    });
    let hosts = ModelHosts::new(models, Arc::new(Fixed(providers)), Arc::default());
    let updates = Mutex::new((String::new(), String::new()));
    let on_delta = |kind: &str, delta: &str| {
        let mut updates = updates.lock().unwrap();
        match kind {
            "thinking" => updates.0.push_str(delta),
            _ => updates.1.push_str(delta),
        }
    };
    let answer = hosts
        .explain(VisionRequest {
            model: HostModel {
                provider: "local".into(),
                model_id: "vision".into(),
                reasoning_level: Some("high".into()),
            },
            image: crate::test_support::png(1, 1, false),
            prompt: None,
            on_delta: Some(&on_delta),
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    assert_eq!(answer.text, "## Result\n\nA settings screen.");
    let updates = updates.lock().unwrap();
    assert_eq!(updates.0, "Inspecting image details.");
    assert_eq!(updates.1, "## Result\n\nA settings screen.");
    let sent = requests.lock().unwrap().remove(0);
    assert!(sent.contains("data:image/png;base64,"), "{sent}");
    sidecar.shutdown().await;
}
