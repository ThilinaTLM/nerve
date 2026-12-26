use serde_json::{Value, json};

use super::*;

#[test]
fn value_equal_policy_changes_show_the_controlling_source_transition() {
    let row = json!({
        "pointer": "/reasoningLevel",
        "before": "high",
        "after": "high",
        "beforeSource": { "source": "recommendation", "profile": "planning" },
        "afterSource": { "source": "requirement", "profile": "planning" },
    });
    assert_eq!(
        change_summary(&row, ("planning", "Planning")),
        "high (unchanged) · set by: Recommended · Planning → Required · Planning"
    );
}

#[test]
fn instruction_changes_and_removals_read_without_inventing_settings() {
    let row = json!({
        "pointer": "/appliedProfile/instructions",
        "before": "Plan first",
        "after": "Implement",
    });
    assert_eq!(change_summary(&row, ("qa", "QA")), "Plan first → Implement");
    assert_eq!(change_value(&Value::Null), "Use settings");
    assert_eq!(change_value(&json!("")), "(empty)");
}

#[test]
fn a_value_change_keeps_the_move_of_its_source() {
    let row = json!({
        "before": "off",
        "after": "low",
        "beforeSource": { "source": "builtin" },
        "afterSource": { "source": "recommendation", "profile": "qa" },
    });
    assert_eq!(
        change_summary(&row, ("qa", "QA")),
        "off → low · set by: Default → Recommended · QA"
    );
}

#[test]
fn permission_rule_sets_show_their_names() {
    let names = [("supervised".to_string(), "Supervise".to_string())];
    let row = json!({
        "pointer": "/permissionRuleSetId", "before": "supervised", "after": "gone",
    });
    let row = with_rule_set_names(&row, &names);
    assert_eq!(change_summary(&row, ("qa", "QA")), "Supervise → gone");
    // Other settings may hold the same word.
    let other = json!({ "pointer": "/model", "value": "supervised" });
    assert_eq!(with_rule_set_names(&other, &names), other);
}

#[test]
fn settings_are_named_and_unknown_pointers_stay() {
    for (pointer, name) in [
        ("/appliedProfile/instructions", "Instructions"),
        ("/reasoningLevel", "Reasoning"),
        ("/tools/python_exec/enabled", "Python"),
        (
            "/tools/bash/settings/maxTimeoutMs",
            "Bash · Maximum timeout",
        ),
        ("/skills/file/a~1b", "File skill · a/b"),
        ("/tools/new_tool/enabled", "/tools/new_tool/enabled"),
        ("/something/else", "/something/else"),
    ] {
        assert_eq!(field_name(pointer), name);
    }
}
