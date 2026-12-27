use serde_json::json;

use super::*;

fn status(name: &str, source: &str, status: &str) -> Value {
    json!({
        "name": name,
        "sourceKind": source,
        "path": format!("/home/me/agent/suggestions/{name}.md"),
        "requiresTrust": status != "not_required",
        "status": status,
        "enabled": true,
    })
}

#[test]
fn a_predicate_waits_for_approval_unless_it_is_shadowed() {
    let waiting = resource(&status("ask", "user", "stale"));
    assert_eq!(waiting["state"], "needs_review");
    assert_eq!(waiting["approval"]["where"], APPROVAL_PLACE);
    assert_eq!(waiting["diagnostics"][0]["code"], "needs-review");

    let mut shadowed = status("ask", "user", "needs_review");
    shadowed["overriddenBy"] = "project".into();
    let shadowed = resource(&shadowed);
    assert_eq!(shadowed["state"], "shadowed");
    assert_eq!(shadowed["shadowedBy"], "project");
    assert_eq!(shadowed["diagnostics"], json!([]));

    let declined = resource(&status("ask", "user", "declined"));
    assert_eq!(declined["state"], "declined");
    assert_eq!(declined["diagnostics"][0]["code"], "declined");
}

#[test]
fn a_broken_file_is_its_own_resource_in_the_scope_of_its_folder() {
    let statuses = [
        status("own", "user", "not_required"),
        status("shipped", "builtin", "not_required"),
    ];
    let diagnostics = [
        json!({ "path": "/home/me/agent/suggestions/bad.md", "level": "error", "code": "x" }),
        json!({ "path": "/work/.nerve/suggestions/other.md", "level": "error", "code": "x" }),
    ];
    let user = resources(
        "user",
        "/home/me/agent/suggestions",
        &statuses,
        &diagnostics,
    );
    let ids: Vec<&str> = user
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert_eq!(ids, ["own", "shipped", "bad"]);
    assert_eq!(user[2]["state"], "invalid");
    assert!(user[1].get("path").is_none());

    let project = resources(
        "project",
        "/home/me/agent/suggestions",
        &statuses,
        &diagnostics,
    );
    assert_eq!(project.len(), 1);
    assert_eq!(project[0]["id"], "other");
}
