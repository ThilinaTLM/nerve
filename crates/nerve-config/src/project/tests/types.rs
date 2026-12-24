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
