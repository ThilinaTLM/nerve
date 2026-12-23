use serde_json::{Value, json};

use super::super::changes::changes;
use super::*;

fn text(recommendations: Value, instructions: &str) -> String {
    let definition = json!({ "recommendations": recommendations, "instructions": instructions });
    let permission = |id: &str| match id {
        "read_only" => "Read only".to_string(),
        other => other.to_string(),
    };
    summary(
        &changes(&definition),
        &Names {
            model: &|_, id| id.to_string(),
            permission: &permission,
            profile: &str::to_string,
        },
    )
}

#[test]
fn a_profile_without_changes_uses_the_defaults() {
    assert_eq!(text(json!({}), ""), "Uses your defaults");
}

#[test]
fn the_summary_names_two_changes_and_counts_the_rest() {
    let recommendations = json!({
        "permissionRuleSetId": "read_only",
        "tools": {
            "plan_present": { "enabled": true, "settings": { "approvalProfile": "coding" } },
            "web_fetch": { "enabled": false },
        },
    });
    assert_eq!(
        text(recommendations, "Be brief."),
        "Permissions Read only · Plan review On · 2 more changes"
    );
}

#[test]
fn instructions_alone_only_count() {
    assert_eq!(text(json!({}), "Be brief."), "1 more change");
}
