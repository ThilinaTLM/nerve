//! One real request through the sidecar and the client, next to the reference's. Ignored:
//! run it with `NERVE_LIVE_HOME` set to a disposable copy of a home.
//!
//! `NERVE_LIVE_HOME=data/storage-66 cargo test -p nerve-pi -- --ignored live --nocapture`

use crate::credentials::{BridgeHost, CredentialStore};
use crate::models::Models;
use crate::ports::{HeaderSecrets, PortFuture, ProviderKeys, SecretError};
use crate::sidecar::Sidecar;
use crate::sidecar::protocol::{StreamEvent, StreamOptions};
use nerve_storage::secrets::SecretStore;
use serde_json::{Value, json};
use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const PROVIDER: &str = "opencode-go";
const MODEL: &str = "hy4-flash";
const MAX_TOKENS: u64 = 1000;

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

fn context() -> Value {
    json!({
        "systemPrompt": "You answer by calling tools.",
        "messages": [{ "role": "user", "content": "What is the weather in Oslo? Use the tool.",
            "timestamp": 1 }],
        "tools": [{ "name": "get_weather", "description": "The current weather of a city.",
            "parameters": { "type": "object", "required": ["city"],
                "properties": { "city": { "type": "string" } } } }],
    })
}

/// The event kinds the client forwards, with runs of one kind collapsed.
fn shape<'a>(events: impl Iterator<Item = &'a str>) -> Vec<String> {
    let kept = [
        "start",
        "text_delta",
        "thinking_delta",
        "toolcall_start",
        "toolcall_delta",
    ];
    let mut shape: Vec<String> = events
        .filter(|kind| kept.contains(kind))
        .map(str::to_owned)
        .collect();
    shape.dedup();
    shape
}

/// What of a final message does not depend on the model's wording.
fn summary(message: &Value) -> Value {
    let blocks = message["content"].as_array().into_iter().flatten();
    let content: Vec<Value> = blocks
        .map(|block| match block["type"].as_str() {
            Some("toolCall") => json!(["toolCall", block["name"], block["arguments"]]),
            kind => json!([kind]),
        })
        .collect();
    let keys = |value: &Value| -> Vec<String> {
        value
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, _)| key.clone())
            .collect()
    };
    json!({
        "keys": keys(message), "usage": keys(&message["usage"]), "role": message["role"],
        "api": message["api"], "provider": message["provider"], "model": message["model"],
        "stopReason": message["stopReason"], "content": content,
    })
}

#[tokio::test]
#[ignore = "calls a real provider"]
async fn a_live_stream_matches_the_references() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let home = std::env::var("NERVE_LIVE_HOME").expect("NERVE_LIVE_HOME");
    let home = std::fs::canonicalize(std::path::Path::new(root).join(home)).unwrap();
    assert!(
        !home.ends_with(".nerve") && !home.ends_with("storage-1"),
        "use a copy"
    );

    let secrets = SecretStore::new(&home);
    let key = secrets
        .get(&format!("provider:{PROVIDER}:apiKey"))
        .await
        .unwrap()
        .expect("the copy has a key");
    let store = Arc::new(CredentialStore::new(secrets));
    let host = BridgeHost::new(
        store,
        home.join("cache/pi-ai-models.json"),
        Arc::new(crate::test_support::Recorder::default()),
    );
    let (_bundle, mut config) = crate::test_support::real_sidecar();
    config.oauth_refresh = false;
    let sidecar = Arc::new(Sidecar::start(config, Arc::new(host)));
    let models = Models::new(
        sidecar.clone(),
        Arc::default(),
        Arc::new(Nothing),
        Arc::new(Nothing),
    );
    models.load_catalog().await.unwrap();
    let resolved = models
        .resolve(PROVIDER, MODEL, &json!({}), true)
        .await
        .unwrap();
    assert_eq!(resolved.model["id"], MODEL);
    let auth = resolved.auth.clone().expect("auth");
    assert!(
        auth.api_key.as_deref() == Some(key.as_str()),
        "the stored key is used"
    );

    let options = StreamOptions {
        api_key: auth.api_key,
        env: auth.env,
        max_tokens: Some(MAX_TOKENS),
        ..StreamOptions::default()
    };
    let stream = models
        .stream(
            &resolved.model,
            &context(),
            &options,
            false,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let events = stream.events();
    let mut kinds = Vec::new();
    let mut arguments = String::new();
    let mut call = None;
    while let Some(event) = events.next().await {
        kinds.push(match event {
            StreamEvent::Start => "start",
            StreamEvent::TextDelta { .. } => "text_delta",
            StreamEvent::ThinkingDelta { .. } => "thinking_delta",
            StreamEvent::ToolcallStart { id, name, .. } => {
                call = Some((id, name));
                "toolcall_start"
            }
            StreamEvent::ToolcallDelta { delta, .. } => {
                arguments.push_str(&delta);
                "toolcall_delta"
            }
        });
    }
    let result = stream.result().await.unwrap();
    sidecar.shutdown().await;
    let message = &result.message;
    println!(
        "ours: {} {:?}",
        summary(message),
        shape(kinds.iter().copied())
    );
    assert_eq!(
        message["stopReason"], "toolUse",
        "{}",
        message["errorMessage"]
    );
    let tool = message["content"]
        .as_array()
        .unwrap()
        .iter()
        .find(|block| block["type"] == "toolCall")
        .expect("a tool call");
    assert_eq!(call.unwrap().1, tool["name"]);
    let streamed: Value = serde_json::from_str(&arguments).unwrap();
    assert_eq!(streamed, tool["arguments"]);

    let mut child = Command::new(format!("{root}/node_modules/.bin/tsx"))
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/tests/live_reference.ts"
        ))
        .arg(format!("{root}/.nerve/worktrees/reference"))
        .env("NERVE_LIVE_KEY", &key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = json!({ "provider": PROVIDER, "modelId": MODEL, "context": context(),
        "maxTokens": MAX_TOKENS });
    let input = serde_json::to_vec(&input).unwrap();
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "the reference script failed");
    let reference: Value = serde_json::from_slice(&output.stdout).unwrap();
    let theirs = reference["events"].as_array().unwrap();
    let theirs = shape(theirs.iter().filter_map(Value::as_str));
    println!("reference: {} {theirs:?}", summary(&reference["message"]));
    assert_eq!(resolved.model.to_string(), reference["model"].to_string());
    assert_eq!(summary(message), summary(&reference["message"]));
    assert_eq!(shape(kinds.iter().copied()), theirs);
}
