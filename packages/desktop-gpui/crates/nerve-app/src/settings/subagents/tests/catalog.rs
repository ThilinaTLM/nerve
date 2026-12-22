use serde_json::json;

use super::*;

fn entry(name: &str, source: &str, usable_by: &str) -> Entry {
    serde_json::from_value(json!({
        "name": name, "source": source, "definition": { "usableBy": usable_by },
    }))
    .unwrap()
}

#[test]
fn a_project_copy_replaces_the_one_below_and_main_agents_are_left_out() {
    let user = [
        entry("explore", "builtin", "subagent"),
        entry("coding", "builtin", "lead"),
        entry("mine", "user", "both"),
    ];
    let project = [
        entry("explore", "project", "subagent"),
        entry("mine", "user", "both"),
    ];
    let listed: Vec<(String, bool)> = rows(&user, Some(&project))
        .iter()
        .map(|r| (r.id(), r.replaced))
        .collect();
    assert_eq!(
        listed,
        [
            ("project:explore".to_string(), false),
            ("user:mine".to_string(), false),
            ("builtin:explore".to_string(), true),
        ]
    );
}

#[test]
fn the_summary_shows_two_changes_and_counts_the_rest() {
    let definition = json!({
        "recommendations": {
            "model": { "provider": "p", "modelId": "m" },
            "tools": { "web_fetch": { "enabled": true } },
        },
        "requirements": { "reasoningLevel": "medium", "permissionRuleSetId": "supervised" },
        "instructions": "Look only.",
    });
    let changes = changes(&definition);
    let names = Names {
        model: &|_, id| id.to_uppercase(),
        permission: &|id| format!("{id}!"),
        profile: &str::to_string,
    };
    assert_eq!(
        summary(&changes, &names),
        "Model M (M) · Permissions supervised! · 2 more changes"
    );
    assert_eq!(
        changes.iter().map(|c| c.required).collect::<Vec<_>>(),
        [Some(false), Some(true), Some(false), None]
    );
    assert_eq!(value_text(&changes[2], &names), "On");
    assert_eq!(summary(&[], &names), "Uses your defaults");
}

#[test]
fn only_a_user_or_project_profile_waits_for_review() {
    let mut row = rows(&[entry("a", "user", "subagent")], None).remove(0);
    row.entry.trust_state = Some("needs_review".into());
    assert_eq!(row.problem(), Some("Waiting for your review"));
    assert!(row.untrusted() && row.launchable());
    row.origin = Origin::Builtin;
    assert_eq!(row.problem(), None);
}
