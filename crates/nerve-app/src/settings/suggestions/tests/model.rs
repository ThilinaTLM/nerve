use super::*;

fn status() -> Status {
    Status {
        definition_key: "builtin:continue".into(),
        name: "continue".into(),
        label: "Continue".into(),
        description: None,
        path: "builtin:continue".into(),
        source_kind: Source::Builtin,
        requires_trust: false,
        status: FileStatus::NotRequired,
        default_enabled: true,
        user_enabled: None,
        project_enabled: None,
        overridden_by: None,
        stale: false,
        condition_summary: None,
        prompt_preview: None,
    }
}

fn choices(writes: &[Value]) -> Vec<(Value, Value)> {
    writes
        .iter()
        .map(|w| (w["scope"].clone(), w["enabled"].clone()))
        .collect()
}

#[test]
fn a_user_change_writes_the_user_layer_only() {
    let writes = status().writes(Layer::User, false, Some("proj_1"));
    assert_eq!(
        writes,
        vec![json!({ "definitionKey": "builtin:continue", "enabled": false, "scope": "user" })]
    );
}

#[test]
fn a_project_choice_that_matches_user_again_is_cleared() {
    let mut s = status();
    s.project_enabled = Some(false);
    assert_eq!(
        s.writes(Layer::Project, true, Some("proj_1")),
        vec![json!({
            "definitionKey": "builtin:continue", "enabled": null,
            "scope": "project", "projectId": "proj_1",
        })]
    );
    assert_eq!(
        choices(&s.writes(Layer::User, false, Some("proj_1"))),
        vec![
            (json!("user"), json!(false)),
            (json!("project"), Value::Null)
        ]
    );
}

#[test]
fn a_project_suggestion_has_a_project_layer_only() {
    let mut s = status();
    s.source_kind = Source::Project;
    assert_eq!(
        choices(&s.writes(Layer::Project, false, Some("proj_1"))),
        vec![(json!("project"), json!(false))]
    );
}

#[test]
fn only_unreviewed_or_changed_files_await_review() {
    let mut s = status();
    assert!(!s.awaits_review());
    s.requires_trust = true;
    for (state, waits) in [
        (FileStatus::NeedsReview, true),
        (FileStatus::Stale, true),
        (FileStatus::Trusted, false),
        (FileStatus::Declined, false),
    ] {
        s.status = state;
        assert_eq!(s.awaits_review(), waits, "{state:?}");
    }
}

#[test]
fn a_form_is_sent_only_when_complete() {
    let mut form = Form {
        name: "review-diff".into(),
        label: " Review diff ".into(),
        description: " ".into(),
        prompt: "Look.".into(),
    };
    assert_eq!(
        form.params(Layer::Project, Some("proj_1")),
        Some(json!({
            "scope": "project", "projectId": "proj_1", "name": "review-diff",
            "label": "Review diff", "prompt": "Look.",
        }))
    );
    assert_eq!(form.params(Layer::Project, None), None);
    for name in ["Review", "a--b", "-a", ""] {
        form.name = name.into();
        assert_eq!(form.params(Layer::User, None), None, "{name}");
    }
}
