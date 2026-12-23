use serde_json::{Value, json};

use super::*;

fn of(entry: Value, user: Value, project: Value, project_owned: bool) -> EnabledLayers {
    layers(
        entry.as_object().expect("an entry"),
        "github",
        &user,
        Some(&project),
        project_owned,
    )
}

#[test]
fn is_on_unless_the_entry_says_otherwise() {
    assert!(of(json!({}), json!({}), json!({}), false).user);
    assert!(!of(json!({ "enabled": false }), json!({}), json!({}), false).user);
}

#[test]
fn a_named_choice_beats_the_defaults_and_the_project_beats_the_user() {
    let result = of(
        json!({}),
        json!({ "mcpServers": { "defaults": false, "servers": { "github": true } } }),
        json!({ "mcpServers": { "servers": { "github": false } } }),
        false,
    );
    assert!(result.user);
    assert!(!result.project);
    assert_eq!(result.value.project, Some(false));
}

#[test]
fn a_projects_own_server_inherits_the_users_decision() {
    let result = of(
        json!({}),
        json!({ "mcpServers": { "defaults": false } }),
        json!({}),
        true,
    );
    assert_eq!(result.value.user, None);
    assert!(!result.value.builtin_default);
    assert!(!result.project);
}

#[test]
fn unused_lists_named_decisions_for_unlisted_servers_only() {
    let overrides = json!({ "mcpServers": { "defaults": false, "servers": { "github": true, "gone": false } } });
    assert_eq!(
        unused_decisions(&overrides, &["github"]),
        [("gone".to_string(), false)]
    );
}

#[test]
fn a_rename_moves_the_decision() {
    let overrides = json!({ "mcpServers": { "servers": { "a/b": false } } });
    assert_eq!(
        rename_change(&overrides, "a/b", "c"),
        Some((
            json!({ "mcpServers": { "servers": { "c": false } } }),
            vec!["/overrides/mcpServers/servers/a~1b".to_string()],
        ))
    );
    let defaults = json!({ "mcpServers": { "defaults": false } });
    assert_eq!(rename_change(&defaults, "a", "b"), None);
}
