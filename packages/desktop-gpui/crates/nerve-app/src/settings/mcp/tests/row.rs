use serde_json::{Value, json};

use super::*;

fn row(changes: Value) -> ServerRow {
    let mut value = json!({
        "name": "github", "scope": "user", "inherited": false,
        "replacesUser": false, "shadowed": false, "transport": "stdio",
        "entry": { "command": "npx", "args": ["-y", "pkg"] },
        "state": "idle", "review": "trusted", "enabled": true, "secrets": [],
    });
    for (key, change) in changes.as_object().expect("fields") {
        value[key] = change.clone();
    }
    serde_json::from_value(value).expect("a row")
}

#[test]
fn says_where_it_comes_from_how_many_tools_and_what_runs() {
    assert_eq!(row(json!({})).summary(), "npx -y pkg");
    assert_eq!(
        row(json!({ "inherited": true, "toolCount": 1 })).summary(),
        "From your settings · 1 tool · npx -y pkg"
    );
    assert_eq!(
        row(json!({ "replacesUser": true, "toolCount": 2, "description": "Docs" })).summary(),
        "Replaces yours · 2 tools · Docs"
    );
    let url = row(json!({ "entry": { "type": "http", "url": "https://x.test/mcp" } }));
    assert_eq!(url.command_line(), "https://x.test/mcp");
}

#[test]
fn only_what_is_not_working_is_a_problem() {
    assert_eq!(row(json!({})).problem(), None);
    assert_eq!(
        row(json!({ "state": "failed" })).problem().as_deref(),
        Some("Could not connect.")
    );
    assert_eq!(
        row(json!({ "state": "needs_review", "review": "needs_review" }))
            .problem()
            .as_deref(),
        Some("Needs review")
    );
    assert_eq!(row(json!({ "state": "declined" })).problem(), None);
}

#[test]
fn an_item_id_names_the_scope_and_the_server() {
    assert_eq!(row(json!({})).item_id(), "user:github");
    assert_eq!(parse_item_id("project:a"), Some((Scope::Project, "a")));
    for bad in ["a", "other:a", "user:", ":a"] {
        assert_eq!(parse_item_id(bad), None, "{bad}");
    }
}
