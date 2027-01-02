use serde_json::json;

use super::*;

fn skill(name: &str, source: &str) -> Skill {
    serde_json::from_value(json!({
        "name": name, "description": "Writes reports", "filePath": format!("/{source}/{name}"),
        "source": source,
    }))
    .unwrap()
}

fn base() -> Value {
    json!({ "skills": { "defaults": {
        "file": true, "nerve": false, "agentBrowser": false, "browserValet": false,
    } } })
}

#[test]
fn a_named_entry_beats_the_default_of_its_layer_and_the_project_beats_the_user() {
    let skills = [skill("a", "user"), skill("b", "nerve")];
    let user = json!({ "skills": { "file": { "a": false }, "defaults": { "nerve": true } } });
    let project = json!({ "skills": { "defaults": { "file": true } } });
    let inherited = base();
    let rows = rows(
        &skills,
        Sides {
            overrides: &user,
            inherited: &inherited,
        },
        Some(Sides {
            overrides: &project,
            inherited: &user,
        }),
        true,
    );
    assert_eq!((rows[0].user, rows[0].project), (false, true));
    assert_eq!((rows[1].user, rows[1].project), (true, true));
    assert!(!rows[1].value.builtin_default);
}

#[test]
fn a_project_skill_has_no_user_layer_and_replaces_the_users_in_the_project() {
    let skills = [skill("a", "user"), skill("a", "project")];
    let (empty, inherited) = (json!({}), base());
    let sides = Sides {
        overrides: &empty,
        inherited: &inherited,
    };
    let layered = rows(&skills, sides, Some(sides), true);
    assert!(layered[0].replaced && !layered[1].replaced);
    assert_eq!(layered[1].value.user, None);
    // Without a project column its row is not listed.
    assert_eq!(rows(&skills, sides, None, false).len(), 1);
}

#[test]
fn an_entry_that_repeats_the_inherited_value_is_no_choice() {
    let inherited = base();
    let file = |value: Value| json!({ "skills": value });
    let same = file(json!({ "file": { "a": true } }));
    assert_eq!(stored(&same, &inherited, "file", "a"), None);
    let differs = file(json!({ "file": { "a": false } }));
    assert_eq!(stored(&differs, &inherited, "file", "a"), Some(false));
    // Under a changed default the entry is read against that default.
    let exception = file(json!({ "defaults": { "file": false }, "file": { "a": true } }));
    assert_eq!(stored(&exception, &inherited, "file", "a"), Some(true));
}

#[test]
fn entries_without_a_skill_are_unused_and_pointers_are_escaped() {
    let skills = [skill("a", "user")];
    let user =
        json!({ "skills": { "file": { "a": false, "gone/~": false }, "nerve": { "x": true } } });
    let inherited = base();
    let sides = Sides {
        overrides: &user,
        inherited: &inherited,
    };
    let rows = rows(&skills, sides, None, false);
    let unused = orphans(&rows, &[(Layer::User, sides)]);
    assert_eq!(
        unused
            .iter()
            .map(|o| (o.kind, o.name.as_str(), o.enabled))
            .collect::<Vec<_>>(),
        [("file", "gone/~", false), ("nerve", "x", true)]
    );
    assert_eq!(pointer("file", "gone/~"), "/overrides/skills/file/gone~1~0");
}

#[test]
fn only_a_waiting_skill_has_a_problem_line() {
    let mut s = skill("a", "project");
    assert!(!s.pending() && s.reviewable());
    s.trust_state = Some(TrustState::NeedsReview);
    s.changed_since_decision = true;
    assert_eq!(s.approval_problem(), Some("Changed since you trusted it"));
    s.trust_state = Some(TrustState::Declined);
    assert!(s.pending() && s.approval_problem().is_none());
    assert_eq!(parse_item(&s.item()), Some((Layer::Project, "a")));
    assert!(s.matches("REPORTS a") && !s.matches("reports zzz"));
}

#[test]
fn a_search_finds_skills_by_their_group() {
    for (source, queries) in [
        ("project", ["project", "proj"]),
        ("user", ["user", "Personal"]),
        ("nerve", ["Nerve", "builtin"]),
        ("agentBrowser", ["agent browser", "browser"]),
        ("browserValet", ["valet", "browser"]),
    ] {
        for query in queries {
            assert!(skill("a", source).matches(query), "{source}: {query}");
        }
        assert!(!skill("a", source).matches("rowser"));
    }
}
