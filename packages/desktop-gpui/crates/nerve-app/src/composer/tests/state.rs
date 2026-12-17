use super::*;

#[test]
fn parses_profile_entries() {
    let p = Profile::from_json(&json!({
        "name": "code-review", "source": "project", "digest": "d",
        "trustState": "needs_review", "applicable": true, "diagnostics": [],
        "definition": { "usableBy": "subagent", "enabled": false }
    }))
    .unwrap();
    assert_eq!(p.label, "Code review");
    assert!(!p.usable_by_lead && p.usable_by_subagent);
    assert!(!p.default_enabled && p.needs_review);
    assert!(p.error.is_some());
    let ok = Profile::from_json(&json!({
        "name": "coding", "digest": "d", "trustState": "trusted", "applicable": true,
        "diagnostics": [], "definition": { "label": "Coding", "usableBy": "lead" }
    }))
    .unwrap();
    assert!(ok.error.is_none() && ok.usable_by_lead && !ok.usable_by_subagent);
}
