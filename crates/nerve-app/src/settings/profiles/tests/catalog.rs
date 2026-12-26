use serde_json::json;

use super::*;

fn entry(name: &str, source: &str, usable_by: &str) -> Entry {
    serde_json::from_value(json!({
        "name": name, "source": source, "definition": { "usableBy": usable_by },
    }))
    .unwrap()
}

fn listed(rows: &[Row]) -> Vec<(String, bool)> {
    rows.iter().map(|r| (r.id(), r.replaced)).collect()
}

#[test]
fn profiles_group_by_origin_keep_their_kind_and_mark_replaced_ones() {
    let user = [
        entry("scout", "builtin", "subagent"),
        entry("planner", "builtin", "lead"),
        entry("mine", "user", "both"),
    ];
    let project = [entry("scout", "project", "subagent")];
    assert_eq!(
        listed(&rows(&user, Some(&project), Some(Kind::Subagent))),
        [
            ("project:scout".to_string(), false),
            ("user:mine".to_string(), false),
            ("builtin:scout".to_string(), true),
        ]
    );
    assert_eq!(
        listed(&rows(&user, None, Some(Kind::Lead))),
        [
            ("user:mine".to_string(), false),
            ("builtin:planner".to_string(), false),
        ]
    );
}

#[test]
fn an_unreadable_file_shows_on_both_pages() {
    let broken = Entry {
        name: "broken".into(),
        source: "user".into(),
        ..Entry::default()
    };
    for kind in [Kind::Lead, Kind::Subagent] {
        let rows = rows(std::slice::from_ref(&broken), None, Some(kind));
        assert_eq!(rows[0].problem(), Some("This file can't be read"));
    }
}

#[test]
fn only_a_user_or_project_profile_waits_for_review() {
    let mut row = rows(&[entry("a", "user", "subagent")], None, None).remove(0);
    row.entry.trust_state = Some("needs_review".into());
    assert_eq!(row.problem(), Some("Waiting for your review"));
    assert!(row.untrusted() && row.launchable());
    row.origin = Origin::Builtin;
    assert_eq!(row.problem(), None);
}
