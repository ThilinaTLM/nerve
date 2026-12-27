use std::path::PathBuf;

use serde_json::json;

use super::*;
use crate::compat_js::CompatBundle;

fn catalog() -> EngineCatalog {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let libraries = PolicyHost::start(CompatBundle::load(&assets).unwrap()).unwrap();
    EngineCatalog::new(Arc::new(Catalog::new().unwrap()), libraries)
}

fn args(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

#[tokio::test]
async fn checks_arguments_after_normalizing_them() {
    let catalog = catalog();
    let errors = catalog
        .argument_errors("read", &args(json!({})), None)
        .await
        .unwrap();
    assert!(errors.starts_with("read: "), "{errors}");
    // A flat question is wrapped before the check.
    let flat = args(json!({ "question": "Continue?" }));
    assert_eq!(catalog.argument_errors("ask_user", &flat, None).await, None);
    assert!(catalog.definition("ask_user").is_some());
}

#[tokio::test]
async fn a_denial_by_the_user_says_that_nothing_ran() {
    let artifact = json!({
        "version": 1,
        "id": "asset_1",
        "role": "overflow_recovery",
        "access": { "kind": "agent_file", "path": "/data/result.json" },
        "availability": "available",
        "format": { "kind": "json", "mediaType": "application/json", "encoding": "utf-8" },
        "size": { "bytes": 2 },
        "label": "Complete tool result payload",
        "recommendedTools": ["read"],
    });
    let result = json!({ "content": "no thanks" });
    let projected = catalog()
        .project_result(ProjectionInput {
            tool_name: "bash".into(),
            project_dir: None,
            args: args(json!({ "command": "ls" })),
            result: result.clone(),
            complete_result: result,
            outcome: ToolCallOutcome::Denied,
            artifacts: Vec::new(),
            payload_artifact: artifact,
            denied_by_user: true,
        })
        .await
        .unwrap();
    assert_eq!(
        projected.blocks,
        [json!({ "type": "text", "text": "bash: denied by user, not run." })]
    );
    assert_eq!(projected.snapshot["terminalOutcomePrecedence"], true);
    assert_eq!(projected.user["argsPreview"]["command"], "ls");
}
