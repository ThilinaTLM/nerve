use super::*;
use nerve_contracts::AgentScope;
use serde_json::json;

fn scope(value: serde_json::Value) -> AgentScope {
    serde_json::from_value(value).unwrap()
}

fn project(id: &str) -> Option<String> {
    (id == "project").then(|| "/workspace".to_owned())
}

#[test]
fn each_scope_has_its_configuration_directory() {
    let paths = ConfigPaths::new("/nerve-home");
    let dir = |value| paths.scope_dir(&scope(value), project).unwrap();
    assert_eq!(
        dir(json!({"scope": "user"})),
        Path::new("/nerve-home/config")
    );
    assert_eq!(
        dir(json!({"scope": "project", "projectId": "project"})),
        Path::new("/workspace/.nerve/config")
    );
    assert_eq!(
        dir(json!({"scope": "conversation", "conversationId": "conv_123"})),
        Path::new("/nerve-home/data/conversations/conv_123/config")
    );
}

#[test]
fn unknown_projects_and_escaping_identifiers_are_refused() {
    let paths = ConfigPaths::new("/nerve-home");
    let missing = scope(json!({"scope": "project", "projectId": "missing"}));
    let error = paths.scope_dir(&missing, project).unwrap_err();
    assert!(error.to_string().contains("Project not found"));
    for id in [
        "",
        ".",
        "..",
        "../conv_123",
        "a/b",
        "a\\b",
        "/absolute",
        "a\u{0}b",
    ] {
        assert!(paths.conversation_config_dir(id).is_err(), "{id:?}");
    }
}
