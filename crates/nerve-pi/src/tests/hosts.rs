use super::*;
use crate::ports::{HeaderSecrets, ProviderKeys, SecretError};
use crate::sidecar::{HostFuture, Sidecar, SidecarHost};
use std::sync::Mutex;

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

struct Codec;

impl crate::images::ImageCodec for Codec {
    fn prepare<'a>(
        &'a self,
        _: &'a [u8],
        _: &'a crate::images::ImagePolicy,
    ) -> crate::images::CodecFuture<'a> {
        unreachable!("no image reaches the codec")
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
    let images = Arc::new(ImagePreparer::new(Arc::new(Codec)));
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
