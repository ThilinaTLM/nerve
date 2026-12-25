use serde_json::{Value, json};

use super::*;
use crate::permissions::tests::{source_of, started, user_file};
use nerve_contracts::TrustedResourceKind;

fn rule(id: &str, priority: i64, enforcement: &str) -> Value {
    json!({"id": id, "enabled": true, "priority": priority, "enforcement": enforcement,
        "when": {"toolNames": ["write"]}, "decision": "prompt"})
}

fn overlay(rules: &[Value]) -> String {
    json!({"schemaVersion": 2, "overlays": [{"ruleSetId": "autonomous", "rules": rules}]})
        .to_string()
}

fn target(scope: &str, rule_set: &str) -> RuleTarget {
    RuleTarget {
        scope: scope.into(),
        project_id: (scope == "project").then(|| "p".into()),
        rule_set_id: rule_set.into(),
    }
}

fn ids(overlays: &Value) -> Vec<&str> {
    overlays["overlays"][0]["rules"]
        .as_array()
        .map(|rules| rules.iter().filter_map(|r| r["id"].as_str()).collect())
        .unwrap_or_default()
}

fn project_file(project: &std::path::Path) -> std::path::PathBuf {
    let path = project.join(".nerve/config/permissions.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    path
}

#[tokio::test]
async fn invalid_files_are_reported_and_never_overwritten() {
    let (f, _) = started().await;
    let user = user_file(&f, "permissions.json");
    std::fs::write(&user, "{ nope").unwrap();
    let project = project_file(&f.project);
    std::fs::write(&project, overlay(&[rule("g", 1, "guardrail")])).unwrap();
    let source = source_of(&f);
    let configuration = source.configuration(Some("p")).await.unwrap();
    assert_eq!(configuration["projectTrust"]["status"], "invalid");
    assert_eq!(configuration["diagnostics"].as_array().unwrap().len(), 2);
    let (user_target, a) = (target("user", "autonomous"), rule("a", 1, "overridable"));
    assert!(source.save_rule(&user_target, None, &a).await.is_err());
    assert_eq!(std::fs::read_to_string(&user).unwrap(), "{ nope");
    assert!(source.configuration(Some("unknown")).await.is_err());
}

#[tokio::test]
async fn single_user_rules_are_saved_renamed_and_deleted() {
    let (f, source) = started().await;
    // Startup creates this document; a missing one needs explicit resolution.
    std::fs::write(user_file(&f, "permissions.json"), overlay(&[])).unwrap();
    let user = target("user", "autonomous");
    let a = rule("a", 10, "overridable");
    source.save_rule(&user, None, &a).await.unwrap();
    let b = rule("b", 20, "overridable");
    source.save_rule(&user, None, &b).await.unwrap();
    let again = rule("a", 30, "overridable");
    assert!(source.save_rule(&user, None, &again).await.is_err());
    let renamed = rule("renamed", 10, "overridable");
    let saved = source
        .save_rule(&user, Some("a".into()), &renamed)
        .await
        .unwrap();
    assert_eq!(ids(&saved["userOverlays"]), ["renamed", "b"]);
    assert!(source.delete_rule(&user, "gone".into()).await.is_err());
    source.delete_rule(&user, "renamed".into()).await.unwrap();
    let empty = source.delete_rule(&user, "b".into()).await.unwrap();
    assert_eq!(empty["userOverlays"]["overlays"], json!([]));
    let missing = target("user", "missing-set");
    assert!(source.save_rule(&missing, None, &a).await.is_err());
    drop(f);
}

#[tokio::test]
async fn project_edits_need_trust_and_trust_their_own_write() {
    let (f, source) = started().await;
    let project = target("project", "autonomous");
    let guardrail = rule("g", 1, "guardrail");
    assert!(source.save_rule(&project, None, &guardrail).await.is_err());
    let a = rule("a", 10, "overridable");
    let saved = source.save_rule(&project, None, &a).await.unwrap();
    assert_eq!(saved["projectTrust"]["status"], "trusted");

    let path = project_file(&f.project);
    let edited = overlay(&[a.clone(), rule("external", 50, "overridable")]);
    std::fs::write(&path, &edited).unwrap();
    let changed = rule("a", 11, "overridable");
    let refused = source.save_rule(&project, Some("a".into()), &changed).await;
    assert!(refused.unwrap_err().to_string().contains("not trusted"));

    // Loading may have upgraded the file: trust what is on disk now.
    trust_project(&f, &path, &std::fs::read_to_string(&path).unwrap()).await;
    let saved = source
        .delete_rule(&project, "external".into())
        .await
        .unwrap();
    assert_eq!(saved["projectTrust"]["status"], "trusted");
    assert_eq!(ids(&saved["projectOverlays"]), ["a"]);

    std::fs::write(&path, "broken").unwrap();
    assert!(source.save_rule(&project, None, &a).await.is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken");
}

async fn trust_project(f: &crate::agent::testing::Fixture, path: &std::path::Path, text: &str) {
    let decision = nerve_contracts::TrustDecision {
        kind: TrustedResourceKind::Permissions,
        project_id: Some("p".into()),
        resource_key: path.to_string_lossy().into_owned(),
        name: None,
        content_digest: crate::trust::bytes_digest(text.as_bytes()),
        status: nerve_contracts::TrustedResourceStatus::Trusted,
        grants: None,
    };
    f.service
        .files()
        .trust
        .decide(decision, None)
        .await
        .unwrap();
}
