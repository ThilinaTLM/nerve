//! Every model of the sidecar's catalog and a set of custom ones, against what the reference
//! makes of them with its own pi-ai: the list, the resolved model and each clamped level.

use super::*;
use crate::sidecar::{HostFuture, Sidecar, SidecarHost};
use flate2::read::GzDecoder;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

struct Host;

impl SidecarHost for Host {
    fn request(&self, _: String, _: Value, _: CancellationToken) -> HostFuture<'_> {
        Box::pin(async { Ok(json!({})) })
    }
}

/// What `reference_catalog.ts` wrote: its custom `providers`, the model `list` and each
/// resolved model with its clamped levels.
fn reference() -> Value {
    let bytes = include_bytes!("fixtures/reference_catalog.json.gz");
    serde_json::from_reader(GzDecoder::new(&bytes[..])).unwrap()
}

fn listed(model: &ListedModel) -> Value {
    let mut entry = json!({
        "provider": model.provider, "modelId": model.model_id, "name": model.name,
        "reasoning": model.reasoning,
        "supportedThinkingLevels": model.supported_thinking_levels, "input": model.input,
        "contextWindow": model.context_window, "maxOutputTokens": model.max_output_tokens,
    });
    if model.faux {
        entry["faux"] = true.into();
    }
    entry
}

#[tokio::test]
async fn the_catalog_resolves_as_the_references_does() {
    let expected = reference();
    let custom = literal_entries(&expected["providers"]);
    let (_bundle, config) = crate::test_support::real_sidecar();
    let sidecar = Sidecar::start(config, Arc::new(Host));
    let result = sidecar
        .call("catalog.get", json!({}), CancellationToken::new())
        .await
        .unwrap();
    sidecar.shutdown().await;
    let snapshot = Snapshot::parse(&result);

    let list: Vec<Value> = snapshot.list(&custom).iter().map(listed).collect();
    let expected_list = expected["list"].as_array().unwrap();
    assert!(expected_list.len() > 500, "{}", expected_list.len());
    for (ours, theirs) in list.iter().zip(expected_list) {
        assert_eq!(ours, theirs);
    }
    assert_eq!(list.len(), expected_list.len());

    for (entry, theirs) in list.iter().zip(expected["models"].as_array().unwrap()) {
        let provider = entry["provider"].as_str().unwrap();
        let id = entry["modelId"].as_str().unwrap();
        let model = snapshot.resolve(provider, id, &custom).unwrap();
        let mut theirs = theirs.clone();
        // pi gives each faux provider a random api id.
        if provider == "nerve-faux" {
            theirs["model"]["api"] = model["api"].clone();
        }
        // As text: the order of `headers` and `compat` reaches the provider.
        assert_eq!(model.to_string(), theirs["model"].to_string());
        let clamps: Vec<&str> = THINKING_LEVELS
            .iter()
            .map(|level| clamp_thinking_level(&model, level))
            .collect();
        assert_eq!(json!(clamps), theirs["clamps"], "{provider}/{id}");
    }
}
