use serde_json::json;

use super::*;

fn target(kind: Kind, scope: Scope, id: &str) -> Target {
    Target {
        id: id.into(),
        kind,
        project_id: (scope == Scope::Project).then(|| "p1".into()),
        scope,
    }
}

fn page(target: &Target) -> Option<(Option<String>, String, Option<String>)> {
    settings_page(target, |_| None).map(|t| (t.project_id, t.page, t.item))
}

#[test]
fn details_opens_the_items_own_page_in_its_scope() {
    let s = |v: &str| Some(v.to_string());
    let profile = target(Kind::AgentProfile, Scope::User, "reviewer");
    let sub = settings_page(&profile, |_| Some("sub-agents")).unwrap();
    assert_eq!(
        (sub.page.as_str(), sub.item),
        ("sub-agents", s("user:reviewer"))
    );
    assert_eq!(
        page(&target(Kind::Skill, Scope::Project, "release-notes")),
        Some((s("p1"), "skills".into(), s("project:release-notes")))
    );
    assert_eq!(
        page(&target(Kind::PromptSuggestion, Scope::User, "triage")),
        Some((None, "suggestions".into(), s("user:triage")))
    );
    assert_eq!(
        page(&target(
            Kind::PermissionOverlay,
            Scope::User,
            "permissions.json"
        )),
        Some((None, "permission-rules".into(), None))
    );
    assert_eq!(
        page(&target(Kind::RuleSet, Scope::User, "careful")),
        Some((None, "permission-rules".into(), s("careful")))
    );
    assert_eq!(
        page(&target(Kind::LaunchCatalog, Scope::Project, "x")),
        None
    );
}

#[test]
fn the_project_only_matters_for_project_items() {
    let a = target(Kind::Skill, Scope::Project, "a");
    let mut b = a.clone();
    b.project_id = Some("p2".into());
    assert!(!same(&a, &b));
    let mut user = target(Kind::Skill, Scope::User, "a");
    let other = user.clone();
    user.project_id = Some("p2".into());
    assert!(same(&user, &other));
}

fn diagnostic(scope: &str, path: &str, code: &str) -> Value {
    json!({ "scope": scope, "path": path, "document": "permissions.json", "code": code })
}

#[test]
fn a_call_blocked_by_a_pending_permission_file_reviews_that_file() {
    let request = json!({ "diagnostics": [
        diagnostic("user", "/h/config/rule-sets/careful.json", "needs-review"),
        diagnostic("user", "/h/config/permissions.json", "needs-review"),
        diagnostic("project", "/p/.nerve/config/permissions.json", "needs-review"),
    ]});
    assert_eq!(
        blocked_targets(&request, Some("p1")),
        [
            target(Kind::RuleSet, Scope::User, "careful"),
            target(Kind::PermissionOverlay, Scope::User, "permissions.json"),
            target(Kind::PermissionOverlay, Scope::Project, "permissions.json"),
        ]
    );
}

#[test]
fn broken_files_and_project_files_without_a_project_have_nothing_to_review() {
    let request = json!({ "diagnostics": [
        diagnostic("user", "/h/config/permissions.json", "invalid-policy"),
        diagnostic("project", "/p/.nerve/config/permissions.json", "needs-review"),
    ]});
    assert!(blocked_targets(&request, None).is_empty());
}
