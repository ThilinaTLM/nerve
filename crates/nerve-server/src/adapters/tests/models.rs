//! The warming half of the engine's port, against the real sidecar: its defaults do
//! nothing, so a missing method here would go unnoticed.

use super::*;
use nerve_config::home::HomeSettings;
use nerve_pi::credentials::{BridgeHost, CredentialStore};
use nerve_pi::sidecar::{Sidecar, SidecarConfig, Timeouts};
use nerve_storage::paths::HomePaths;
use std::sync::Mutex;

/// Answers every request with a refusal and keeps the bodies.
async fn provider() -> (String, Arc<Mutex<Vec<Value>>>) {
    let bodies: Arc<Mutex<Vec<Value>>> = Arc::default();
    let seen = bodies.clone();
    let answer = move |body: String| async move {
        seen.lock()
            .unwrap()
            .push(serde_json::from_str(&body).unwrap());
        (axum::http::StatusCode::BAD_REQUEST, "refused")
    };
    let router = axum::Router::new().fallback(answer);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    (url, bodies)
}

#[tokio::test]
async fn warming_reaches_pi_and_replays_the_request_with_one_token() {
    let home = tempfile::tempdir().unwrap();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let script = home.path().join("sidecar");
    let built = std::process::Command::new("node")
        .arg(format!("{root}/crates/nerve-pi/sidecar/build.mjs"))
        .arg(&script)
        .status()
        .unwrap();
    assert!(built.success(), "building the sidecar needs `pnpm install`");
    let host = BridgeHost::new(
        Arc::new(CredentialStore::new(SecretStore::new(home.path()))),
        home.path().join("models.json"),
        Arc::new(crate::effects::Effects::default()),
    );
    let config = SidecarConfig {
        node: "node".into(),
        script: script.join("main.js"),
        env: Vec::new(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        dev_bench: false,
        test_providers: false,
        oauth_refresh: false,
        timeouts: Timeouts::default(),
    };
    let sidecar = Arc::new(Sidecar::start(config, Arc::new(host)));
    let secrets = Arc::new(Secrets(SecretStore::new(home.path())));
    let catalog: Arc<nerve_pi::catalog::Catalog> = Arc::default();
    let pi =
        nerve_pi::models::Models::new(sidecar.clone(), catalog.clone(), secrets.clone(), secrets);
    let settings = HomeSettings::new(HomePaths::new(home.path()));
    let models = PiModels::new(
        Catalogue::new(pi, catalog),
        Arc::new(ProviderSettings::new(settings)),
    );

    let (url, bodies) = provider().await;
    let request = ModelRequest {
        resolved: ResolvedModel {
            model: json!({
                "id": "claude", "name": "Claude", "provider": "anthropic", "baseUrl": url,
                "api": "anthropic-messages", "reasoning": false, "input": ["text"],
                "cost": { "input": 3, "output": 15, "cacheRead": 0.3, "cacheWrite": 3.75 },
                "promptCache": { "short": 300 }, "contextWindow": 200_000, "maxTokens": 8000,
            }),
            api_key: Some("key".into()),
            headers: None,
            env: None,
        },
        system_prompt: "Be brief.".into(),
        messages: vec![json!({ "role": "user", "content": "hello", "timestamp": 1 })],
        max_tokens: Some(4000),
        ..ModelRequest::default()
    };
    let plan = models.warming_plan(&request).await.unwrap();
    assert_eq!(
        plan,
        json!({ "replayable": true, "ttlMs": 300_000, "delayMs": 270_000 })
    );
    let model = &request.resolved.model;
    let decision = models.warming_evaluate(model, 100_000, "streaming").await;
    assert_eq!(decision.unwrap()["action"], "warm");

    let refresh = models
        .warm(request, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(refresh.message["stopReason"], "error");
    let bodies = bodies.lock().unwrap().clone();
    assert_eq!(bodies.len(), 1, "a refresh is not retried");
    assert_eq!(bodies[0]["max_tokens"], 1);
    assert_eq!(bodies[0]["messages"][0]["role"], "user");
    sidecar.shutdown().await;
}
