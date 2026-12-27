use serde_json::{Value, json};

use super::*;

fn rule(patch: Value) -> Value {
    let mut rule = json!({
        "id": "r1",
        "enabled": true,
        "priority": 1,
        "enforcement": "overridable",
        "when": {},
        "decision": "prompt",
    });
    for (key, value) in patch.as_object().expect("an object") {
        rule[key] = value.clone();
    }
    rule
}

fn check(patch: Value, origin: Origin, siblings: &[Value]) -> Result<Value, String> {
    validate(&rule(patch).to_string(), origin, siblings, 0)
}

#[test]
fn every_condition_the_editor_accepts_is_sent_unchanged() {
    let when = json!({
        "toolNames": ["read"],
        "toolKinds": ["filesystem"],
        "toolGroups": ["web"],
        "baseRisks": ["write"],
        "primaryArgument": { "operator": "in", "value": ["a", 1, true] },
        "primaryTarget": { "kind": "path", "root": "project", "pattern": "src/**" },
        "targets": { "quantifier": "all", "matcher": { "access": "read" } },
        "arguments": [{ "path": "args.a.b", "operator": "exists", "value": false }],
    });
    let sent = check(json!({ "when": when.clone() }), Origin::User, &[]).expect("valid");
    assert_eq!(sent["when"], when);
}

#[test]
fn an_unknown_key_is_refused_rather_than_dropped() {
    // Dropping any of these would widen what the rule matches.
    for patch in [
        json!({ "extra": 1 }),
        json!({ "when": { "toolName": ["bash"] } }),
        json!({ "when": { "primaryTarget": { "path": "a" } } }),
        json!({ "when": { "primaryArgument": { "operator": "glob", "value": "a", "x": 1 } } }),
        json!({ "when": { "targets": { "quantifier": "any", "matcher": {}, "x": 1 } } }),
    ] {
        let error = check(patch.clone(), Origin::User, &[]).expect_err("refused");
        assert!(error.contains("Unrecognized key"), "{patch}: {error}");
    }
}

#[test]
fn a_value_the_daemon_cannot_parse_is_refused() {
    for patch in [
        json!({ "decision": "Allow" }),
        json!({ "enforcement": "soft" }),
        json!({ "enabled": "true" }),
        json!({ "priority": 1.5 }),
        json!({ "priority": 1001 }),
        json!({ "id": "Has Space" }),
        json!({ "id": "-a" }),
        json!({ "description": "   " }),
        json!({ "when": null }),
        json!({ "when": { "toolNames": [] } }),
        json!({ "when": { "toolNames": ["  "] } }),
        json!({ "when": { "toolKinds": ["shell"] } }),
        json!({ "when": { "primaryArgument": { "operator": "in", "value": [] } } }),
        json!({ "when": { "primaryArgument": { "operator": "equals" } } }),
        json!({ "when": { "arguments": [{ "path": "command", "operator": "exists", "value": true }] } }),
        json!({ "when": { "primaryTarget": { "kind": "url", "root": "project" } } }),
        json!({ "when": { "primaryTarget": { "root": "project", "pattern": "../x" } } }),
    ] {
        assert!(check(patch.clone(), Origin::User, &[]).is_err(), "{patch}");
    }
    let missing = validate(r#"{"id":"r1"}"#, Origin::User, &[], 0).expect_err("refused");
    assert!(missing.contains("decision:"), "{missing}");
    assert_eq!(
        validate("{", Origin::User, &[], 0),
        Err("Invalid JSON. Check quotes, commas and brackets.".to_string())
    );
}

#[test]
fn strings_are_trimmed_as_the_daemon_stores_them() {
    let sent = check(
        json!({ "id": " r1 ", "description": " Why ", "priority": 2.0, "when": { "toolNames": [" bash "] } }),
        Origin::User,
        &[],
    )
    .expect("valid");
    assert_eq!(sent["id"], "r1");
    assert_eq!(sent["description"], "Why");
    assert_eq!(sent["priority"], json!(2));
    assert_eq!(sent["when"]["toolNames"], json!(["bash"]));
}

#[test]
fn guardrails_never_allow_and_only_users_have_them() {
    let allow = json!({ "enforcement": "guardrail", "decision": "allow" });
    assert!(check(allow, Origin::User, &[]).is_err());
    let guardrail = json!({ "enforcement": "guardrail", "decision": "deny" });
    assert!(check(guardrail.clone(), Origin::User, &[]).is_ok());
    let error = check(guardrail, Origin::Project, &[]).expect_err("refused");
    assert!(error.contains("only overridable rules"), "{error}");
}

#[test]
fn a_project_cannot_allow_nerve_owned_roots() {
    for when in [
        json!({ "primaryTarget": { "root": "nerve_home" } }),
        json!({ "targets": { "quantifier": "any", "matcher": { "root": "nerve_data" } } }),
    ] {
        let patch = json!({ "when": when.clone(), "decision": "allow" });
        assert!(
            check(patch.clone(), Origin::Project, &[]).is_err(),
            "{when}"
        );
        assert!(check(patch, Origin::User, &[]).is_ok());
        let deny = json!({ "when": when, "decision": "deny" });
        assert!(check(deny, Origin::Project, &[]).is_ok());
    }
}

#[test]
fn ids_and_priorities_are_unique_in_the_overlay() {
    let siblings = [rule(json!({}))];
    let error = check(json!({}), Origin::User, &siblings).expect_err("refused");
    assert!(error.contains("rules.1.id") && error.contains("rules.1.priority"));
    // The same priority is free in the other enforcement class.
    let other = json!({ "id": "r2", "enforcement": "guardrail" });
    assert!(check(other, Origin::User, &siblings).is_ok());
}

#[test]
fn the_document_holds_at_most_256_rules() {
    let source = rule(json!({})).to_string();
    assert!(validate(&source, Origin::User, &[], 255).is_ok());
    assert!(validate(&source, Origin::User, &[], 256).is_err());
}

#[test]
fn a_new_rule_takes_a_free_id_and_priority_and_is_valid() {
    let siblings = [rule(json!({ "id": "new-rule-1", "priority": 0 }))];
    let source = template(&siblings);
    let sent = validate(&source, Origin::Project, &siblings, 0).expect("valid");
    assert_eq!(sent["id"], "new-rule-2");
    assert_eq!(sent["priority"], 1);
    assert_eq!(sent["decision"], "prompt");
}

#[test]
fn summaries_say_what_applies() {
    let configuration = json!({
        "userOverlays": { "overlays": [{ "ruleSetId": "auto", "rules": [rule(json!({}))] }] },
        "projectOverlays": { "overlays": [{ "ruleSetId": "auto", "rules": [rule(json!({})), rule(json!({}))] }] },
        "projectTrust": { "status": "needs_review" },
    });
    assert_eq!(
        overlay_summary(&configuration, "auto"),
        "1 user override · 2 project overrides (not applied)"
    );
    assert_eq!(overlay_summary(&configuration, "other"), "No overrides");
    assert_eq!(
        summary(&rule(
            json!({ "when": { "toolNames": ["bash", "read"] }, "decision": "deny" })
        )),
        "priority 1 · bash, read · 1 condition · Block"
    );
    assert_eq!(
        summary(&rule(json!({}))),
        "priority 1 · Any tool · 0 conditions · Ask"
    );
    assert!(summary(&rule(json!({ "decision": "audit" }))).ends_with("\"audit\""));
}
