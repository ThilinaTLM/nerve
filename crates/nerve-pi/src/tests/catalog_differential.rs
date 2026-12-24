//! Every model of the sidecar's catalog and a set of custom ones, against what the reference
//! makes of them with its own pi-ai: the list, the resolved model and each clamped level.

use super::*;
use crate::sidecar::{HostFuture, Sidecar, SidecarHost};
use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

struct Host;

impl SidecarHost for Host {
    fn request(&self, _: String, _: Value, _: CancellationToken) -> HostFuture<'_> {
        Box::pin(async { Ok(json!({})) })
    }
}

/// Custom entries that take every branch of `toPiModel`.
fn providers() -> Value {
    let cost = json!({ "input": 1, "output": 2, "cacheRead": 0.1, "cacheWrite": 0.2,
        "tiers": [{ "inputTokensAbove": 272000, "input": 2, "output": 3, "cacheRead": 0.2,
            "cacheWrite": 0.4 }] });
    let model = |provider: &str, id: &str, reasoning: bool| {
        json!({ "provider": provider, "modelId": id, "name": id, "reasoning": reasoning,
            "supportedThinkingLevels": ["off"], "input": ["text"], "cost": cost,
            "contextWindow": 1000, "maxTokens": 100 })
    };
    let mut levels = model("local", "levels", true);
    levels["supportedThinkingLevels"] = json!(["off", "low", "xhigh"]);
    let mut mapped = model("local", "mapped", true);
    mapped["supportedThinkingLevels"] = json!(["high", "max"]);
    mapped["thinkingLevelMap"] = json!({ "high": "hard", "max": null, "low": "l" });
    let mut advanced = model("local", "advanced", false);
    advanced["samplingParams"] = json!({ "temperature": 0.4, "top_k": 20 });
    advanced["headers"] = json!({ "x-b": { "value": "2" }, "x-a": { "value": "3" } });
    advanced["compat"] = json!({ "supportsStore": false });
    let inherited = |provider: &str, id: &str| {
        json!({ "provider": provider, "modelId": id, "name": id, "reasoning": true,
            "supportedThinkingLevels": ["off", "high"], "input": ["text", "image"],
            "cost": cost, "contextWindow": 5, "maxTokens": 6 })
    };
    json!({
        "providers": [{ "id": "local", "api": "openai-completions", "baseUrl": "http://local/v1",
            "headers": { "x-provider": { "value": "1" } }, "compat": { "supportsStore": true } }],
        "models": [
            levels, mapped, advanced, model("local", "plain", false),
            // Built-in providers: the template supplies the connection.
            inherited("openai", "not-in-the-catalog"),
            inherited("anthropic", "also-new"),
            model("openrouter", "openai/gpt-5", false),
            // Unusable: an unknown provider without a connection.
            model("nowhere", "x", false),
        ],
    })
}

fn reference(custom: &[Value]) -> Option<Value> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let worktree = format!("{root}/.nerve/worktrees/reference");
    if !std::path::Path::new(&worktree)
        .join("node_modules")
        .exists()
    {
        return None;
    }
    let mut child = Command::new(format!("{root}/node_modules/.bin/tsx"))
        .arg(format!(
            "{}/src/tests/reference_catalog.ts",
            env!("CARGO_MANIFEST_DIR")
        ))
        .arg(&worktree)
        .env_remove("NERVE_DEV_SCRIPTED_PROVIDER")
        .env_remove("NERVE_DESKTOP_DEV_SLOT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("tsx runs");
    let input = serde_json::to_vec(custom).unwrap();
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "the reference script failed");
    Some(serde_json::from_slice(&output.stdout).unwrap())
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
    let custom = literal_entries(&providers());
    let Some(expected) = reference(&custom) else {
        eprintln!("skipped: no reference worktree with node_modules");
        return;
    };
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
