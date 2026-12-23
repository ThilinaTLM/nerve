use serde_json::{Value, json};

use super::*;

fn resource(patch: Value) -> ConfigurationResource {
    let mut value = json!({
        "kind": "skill",
        "id": "release-notes",
        "scope": "project",
        "path": "/p/.nerve/skills/release-notes/SKILL.md",
        "state": "active",
        "diagnostics": [],
    });
    for (key, v) in patch.as_object().unwrap() {
        value[key] = v.clone();
    }
    serde_json::from_value(value).unwrap()
}

fn error(message: &str) -> Value {
    json!({ "level": "error", "code": "bad", "message": message })
}

fn agents(_: Scope, _: &str) -> Option<&'static str> {
    None
}

fn one(patch: Value) -> Option<Entry> {
    entry(&resource(patch), &agents)
}

fn list(patches: &[Value], shown: &[&str]) -> Vec<Entry> {
    let resources: Vec<_> = patches.iter().cloned().map(resource).collect();
    let shown: Vec<String> = shown.iter().map(|s| s.to_string()).collect();
    entries(&resources, &shown, &agents)
}

#[test]
fn only_waiting_and_broken_resources_get_an_entry() {
    assert_eq!(one(json!({})), None);
    let warning = json!({ "level": "warning", "code": "w", "message": "meh" });
    assert_eq!(one(json!({ "diagnostics": [warning] })), None);
    assert_eq!(one(json!({ "state": "disabled" })), None);
    assert_eq!(one(json!({ "scope": "builtin", "state": "invalid" })), None);
    let broken = one(json!({ "diagnostics": [error("x")] })).unwrap();
    assert_eq!(broken.group, Group::Broken);
    let waiting = one(json!({ "state": "needs_review" })).unwrap();
    assert_eq!(waiting.group, Group::Review);
    // A decline is final: it never asks for attention.
    assert_eq!(one(json!({ "state": "declined" })), None);
}

#[test]
fn an_entry_says_what_it_is_and_why() {
    let broken = one(json!({
        "kind": "launch-catalog",
        "id": "definitions.json",
        "state": "invalid",
        "diagnostics": [error("order must be 0, 1, 2"), error("second")],
    }))
    .unwrap();
    assert_eq!(broken.title, "Launch definitions can't load");
    assert_eq!(broken.origin, PROJECT_ORIGIN);
    assert_eq!(broken.detail, "order must be 0, 1, 2");
    assert_eq!(broken.ask_agent, Some(AskAgent::Fix));

    let upgrade = one(json!({
        "kind": "extension",
        "id": "csv",
        "scope": "user",
        "state": "incompatible",
        "diagnostics": [error("built for an older Nerve")],
    }))
    .unwrap();
    assert_eq!(upgrade.title, "Extension csv needs an upgrade");
    assert_eq!(upgrade.origin, USER_ORIGIN);
    assert_eq!(upgrade.ask_agent, Some(AskAgent::Upgrade));

    let waiting = one(json!({ "state": "needs_review" })).unwrap();
    assert_eq!(waiting.title, "Skill release-notes");
    assert_eq!(waiting.detail, "Not used until you trust it.");
    assert_eq!(waiting.ask_agent, None);
}

#[test]
fn review_lands_in_the_scope_and_page_that_holds_the_item() {
    let target = |patch: Value| {
        let mut patch = patch;
        if patch.get("state").is_none() {
            patch["state"] = json!("needs_review");
        }
        one(patch)
            .unwrap()
            .target
            .map(|t| (t.scope, t.page, t.item))
    };
    let project = Scope::Project;
    let item = |s: &str| Some(s.to_string());
    assert_eq!(
        target(json!({})),
        Some((project, "skills", item("project:release-notes")))
    );
    assert_eq!(
        target(json!({ "kind": "permission-overlay", "id": "permissions" })),
        Some((project, "permission-rules", None))
    );
    assert_eq!(
        target(json!({ "kind": "agent-preferences", "id": "agent.json" })),
        Some((project, "general", None))
    );
    assert_eq!(
        target(json!({ "kind": "agent-profile", "id": "reviewer" })),
        Some((project, "agents", item("project:reviewer")))
    );
    let helper = entry(
        &resource(json!({ "kind": "agent-profile", "id": "helper", "state": "needs_review" })),
        &|scope, name| (scope == project && name == "helper").then_some("sub-agents"),
    );
    assert_eq!(helper.unwrap().target.unwrap().page, "sub-agents");
    assert_eq!(
        target(json!({ "kind": "extension", "id": "csv", "scope": "user" })),
        Some((Scope::User, "extensions", item("csv")))
    );
    assert_eq!(
        target(json!({ "kind": "mcp-servers", "id": "github" })),
        Some((project, "mcp-servers", item("project:github")))
    );
    assert_eq!(
        target(json!({ "kind": "mcp-servers", "id": "github", "scope": "user" })),
        Some((Scope::User, "mcp-servers", item("user:github")))
    );
    assert_eq!(
        target(json!({ "kind": "mcp-servers", "id": "mcp.json" })),
        Some((project, "mcp-servers", None))
    );
    assert_eq!(
        target(json!({ "kind": "prompt-suggestion", "id": "next" })),
        Some((project, "suggestions", None))
    );
    // A broken skill has no review page: its details are the list.
    assert_eq!(
        target(json!({ "state": "invalid", "diagnostics": [error("x")] })),
        Some((project, "skills", None))
    );
}

#[test]
fn files_other_health_entries_show_are_left_to_them() {
    let settings = json!({
        "kind": "permission-overlay", "id": "permissions", "scope": "user",
        "path": "/home/u/.nerve/config/permissions.json", "state": "invalid",
        "diagnostics": [error("priority")],
    });
    let launch = json!({
        "kind": "launch-catalog", "id": "definitions.json",
        "path": "/p/.nerve/launches/definitions.json", "state": "invalid",
        "diagnostics": [error("order")],
    });
    let skill = json!({ "state": "needs_review" });
    let found = list(
        &[settings.clone(), launch.clone(), skill.clone(), skill],
        &[
            "/home/u/.nerve/config/permissions.json",
            "/p/.nerve/launches/definitions.json/",
        ],
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, Kind::Skill);
    assert_eq!(list(&[settings, launch], &[]).len(), 2);
}

#[test]
fn counts_hold_waiting_items_only() {
    let found = list(
        &[
            json!({ "state": "needs_review" }),
            json!({ "kind": "permission-overlay", "id": "p", "state": "needs_review" }),
            json!({ "kind": "extension", "id": "csv", "scope": "user", "state": "invalid",
                    "diagnostics": [error("x")] }),
        ],
        &[],
    );
    let counts = counts(&found);
    assert_eq!((counts.project, counts.user), (2, 0));
    assert_eq!(
        counts.project_pages,
        BTreeMap::from([("skills", 1), ("permission-rules", 1)])
    );
    assert!(counts.user_pages.is_empty());
    assert_eq!(counts.page("skills"), 1);
    assert_eq!(counts.page("extensions"), 0);
}

#[test]
fn the_agent_prompt_names_the_item_and_grants_nothing() {
    let found = list(
        &[json!({
            "kind": "launch-catalog", "id": "definitions.json",
            "path": "/p/.nerve/launches/definitions.json", "state": "invalid",
            "diagnostics": [{ "level": "error", "code": "order", "message": "bad order",
                              "pointer": "/definitions/2/order" }],
        })],
        &[],
    );
    let prompt = ask_agent_prompt(&found[0]);
    for part in [
        "launch-catalog",
        "definitions.json",
        "project (from the repository)",
        "/p/.nerve/launches/definitions.json",
        "[error] order: bad order (/definitions/2/order)",
        "Do not approve or trust anything",
    ] {
        assert!(prompt.contains(part), "{part}");
    }
}

#[test]
fn the_welcome_reminds_of_waiting_project_items_only() {
    let found = list(
        &[
            json!({ "state": "needs_review" }),
            json!({ "id": "other", "state": "declined" }),
            json!({ "id": "mine", "scope": "user", "state": "needs_review" }),
            json!({ "id": "broken", "state": "invalid", "diagnostics": [error("x")] }),
        ],
        &[],
    );
    let ids: Vec<_> = project_review(&found).map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["release-notes"]);
    assert_eq!(review_reminder(1), "1 project file needs your review");
    assert_eq!(review_reminder(3), "3 project files need your review");
}
