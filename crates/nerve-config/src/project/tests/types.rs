use serde_json::json;

use super::*;

/// Runs the chain of a type like the engine does.
fn upgrade(kind: &Arc<dyn ProjectType>, raw: Value) -> Result<Value, String> {
    let (field, absent) = kind.version();
    let version = raw[field].as_u64().unwrap_or(absent);
    let mut value = raw;
    value[field] = version.into();
    for next in version..kind.current_version() {
        value = kind.migrate(next, value).map_err(|e| e.0)?;
    }
    kind.validate(&value).map_err(|e| e.0)
}

#[test]
fn capabilities_upgrade_renames_and_drops_moved_keys() {
    let raw = json!({
        "schemaVersion": 2,
        "tools": {"plan_mode_present": {"enabled": true}, "explore": {"enabled": false}, "jira": {"enabled": true}},
        "toolSettings": {"explain_image": {"model": "x"}},
        "skills": {"file": {"a": true}}
    });
    let kind = capabilities();
    assert_eq!(
        kind.upgrade_notice(&raw).as_deref(),
        Some(MOVED_KEYS_NOTICE)
    );
    assert_eq!(
        upgrade(&kind, raw).unwrap(),
        json!({"schemaVersion": 4, "overrides": {
            "tools": {"plan_present": {"enabled": true}, "subagents": {"enabled": false}},
            "skills": {"file": {"a": true}}
        }})
    );
    let clash = json!({"tools": {"explore": {}, "subagent_prompt": {}}, "schemaVersion": 2});
    assert_eq!(
        upgrade(&kind, clash).unwrap_err(),
        "Duplicate renamed tool: subagents"
    );
}

#[test]
fn subagent_enablement_becomes_a_catalog() {
    let kind = subagent_catalog();
    assert_eq!(
        upgrade(&kind, json!({"enabled": {"a": false}})).unwrap(),
        json!({"version": 2, "schemaVersion": 1, "profiles": {"a": {"enabled": false}}})
    );
    assert!(upgrade(&kind, json!({"enabled": {}, "extra": 1})).is_err());
}

#[test]
fn profile_descriptions_become_when_to_use() {
    let converted = convert::convert_profile_document(&json!({
        "name": "a", "description": "d",
        "requirements": {"skills": {"defaults": {}}}
    }))
    .unwrap();
    assert_eq!(
        converted,
        json!({"name": "a", "requirements": {}, "whenToUse": "d"})
    );
    let conflict = json!({"description": "d", "whenToUse": "e"});
    assert!(convert::convert_profile_document(&conflict).is_err());
}

#[test]
fn rules_naming_removed_tools_move_to_quick_script() {
    let rules = [
        json!({"id": "a", "enforcement": "overridable", "priority": 0, "decision": "deny",
               "when": {"toolNames": ["jira_search_boards", "bash"]}}),
        json!({"id": "b", "enforcement": "overridable", "priority": -1, "decision": "allow",
               "when": {"toolNames": ["jira_get_board"]}}),
    ];
    let mut losses = Vec::new();
    let (result, changed) =
        rules::convert_removed_tool_rules(&rules, &mut |loss| losses.push(loss)).unwrap();
    assert!(changed);
    assert_eq!(result[0]["when"], json!({"toolNames": ["bash"]}));
    assert_eq!(result[1]["enabled"], false);
    assert_eq!(
        result[2],
        json!({"id": "a-quick-script", "enforcement": "overridable", "priority": 1, "decision": "deny",
               "when": {"toolNames": ["quick_script"], "primaryArgument":
                   {"operator": "in", "value": ["jira.projects.get", "jira.request"]}}})
    );
    assert!(losses[0].contains("has no typed operation"));
}

fn rule(id: &str, priority: i64, when: Value, decision: &str) -> Value {
    json!({
        "id": id, "enabled": true, "priority": priority, "enforcement": "overridable",
        "when": when, "decision": decision
    })
}

fn overlay(rules: &[Value]) -> Value {
    json!({"schemaVersion": 2, "overlays": [{"ruleSetId": "supervised", "rules": rules}]})
}

#[test]
fn the_permission_upgrade_renames_only_the_planning_selector() {
    let mut planning = rule(
        "planning",
        1,
        json!({"toolNames": ["plan_mode_present", "bash"]}),
        "prompt",
    );
    planning["description"] = "plan_mode_present stays in text".into();
    let migrated = upgrade(&permissions(), overlay(&[planning])).unwrap();
    let rule = &migrated["overlays"][0]["rules"][0];
    assert_eq!(rule["when"]["toolNames"], json!(["plan_present", "bash"]));
    assert_eq!(rule["description"], "plan_mode_present stays in text");
}

#[test]
fn removed_tool_rules_are_converted_or_disabled_and_reported() {
    let other = rule("other", 6, json!({"toolNames": ["bash"]}), "prompt");
    let mut old = overlay(&[
        rule(
            "comments",
            1,
            json!({"toolNames": ["jira_manage_comment"]}),
            "allow",
        ),
        rule(
            "mixed",
            2,
            json!({"toolNames": ["jira_get_issue", "read"]}),
            "allow",
        ),
        rule(
            "by-argument",
            3,
            json!({"toolNames": ["jira_update_issue"], "arguments": [
                {"path": "args.issue_key", "operator": "glob", "value": "APP-*"}
            ]}),
            "allow",
        ),
        rule(
            "boards",
            4,
            json!({"toolNames": ["jira_get_board"]}),
            "allow",
        ),
        rule(
            "images",
            5,
            json!({"toolGroups": ["imageGeneration"]}),
            "deny",
        ),
        other.clone(),
    ]);
    old["version"] = 2.into();
    let kind = permissions();
    let notice = kind.upgrade_notice(&old).unwrap();
    assert!(notice.contains("converted to quick_script operation rules"));
    assert!(notice.contains("by-argument"), "{notice}");
    let migrated = upgrade(&kind, old).unwrap();
    let rules = migrated["overlays"][0]["rules"].as_array().unwrap();
    let by_id = |id: &str| rules.iter().find(|rule| rule["id"] == id).unwrap();
    assert_eq!(
        by_id("comments")["when"],
        json!({"toolNames": ["quick_script"], "primaryArgument": {
            "operator": "in",
            "value": ["jira.comments.add", "jira.comments.update", "jira.comments.delete"]
        }})
    );
    assert_eq!(by_id("mixed")["when"]["toolNames"], json!(["read"]));
    let split = by_id("mixed-quick-script");
    assert_eq!(split["when"]["toolNames"], json!(["quick_script"]));
    assert_eq!(split["decision"], "allow");
    assert_eq!(by_id("by-argument")["enabled"], false);
    assert_eq!(by_id("boards")["enabled"], false);
    assert_eq!(by_id("images")["when"]["toolGroups"], json!(["imagegen"]));
    assert_eq!(by_id("other"), &other);
    let slots: std::collections::HashSet<String> = rules
        .iter()
        .map(|rule| format!("{}:{}", rule["enforcement"], rule["priority"]))
        .collect();
    assert_eq!(slots.len(), rules.len());
}

#[test]
fn the_removed_launch_tool_is_dropped_from_rules() {
    let named =
        |id: &str, priority, names: Value| rule(id, priority, json!({"toolNames": names}), "allow");
    let mut old = overlay(&[
        named("only", 1, json!(["launch"])),
        named("shared", 2, json!(["launch", "bash"])),
        named("other", 3, json!(["read"])),
        rule(
            "scoped",
            4,
            json!({"toolNames": ["launch", "bash"],
                   "primaryArgument": {"operator": "glob", "value": "start"}}),
            "allow",
        ),
    ]);
    old["version"] = 3.into();
    let kind = permissions();
    let migrated = upgrade(&kind, old).unwrap();
    let rules = migrated["overlays"][0]["rules"].as_array().unwrap();
    let found: Vec<Value> = rules
        .iter()
        .map(|rule| json!([rule["id"], rule["when"]["toolNames"]]))
        .collect();
    assert_eq!(
        json!(found),
        json!([
            ["shared", ["bash"]],
            ["other", ["read"]],
            ["scoped", ["bash"]]
        ])
    );
    assert_eq!(rules[2]["enabled"], false);
    let only =
        json!({"version": 3, "overlays": [{"rules": [named("only", 1, json!(["launch"]))]}]});
    let notice = kind.upgrade_notice(&only).unwrap();
    assert!(notice.contains("removed launch tool"), "{notice}");
}
