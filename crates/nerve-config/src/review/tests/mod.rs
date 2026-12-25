use std::sync::Arc;

use super::*;
use crate::agent::testing::fixture;
use crate::permissions::tests::Engine;

struct Nothing;

#[async_trait]
impl Decided for Nothing {
    async fn decided(&self, _: &ReviewTarget, _: Option<&Path>) -> Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_decision_applies_to_the_reviewed_bytes_and_marks_what_is_new() {
    let f = fixture().await;
    let review = ReviewService::new(
        f.service.clone(),
        Arc::new(Engine),
        Arc::new(Nothing),
        Vec::new(),
    );
    let path = f.project.join(".nerve/config/permissions.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = |command: &str| {
        let rule = |id: &str, when: Value| {
            json!({"id": id, "enabled": true, "priority": 0, "enforcement": "overridable",
                "when": when, "decision": "allow"})
        };
        let exact = json!({"operator": "equals", "value": command});
        json!({"version": 4, "schemaVersion": 2, "overlays": [{"ruleSetId": "autonomous",
        "rules": [
            rule("one", json!({"toolNames": ["bash"], "primaryArgument": exact})),
            rule("all", json!({})),
        ]}]})
        .to_string()
    };
    std::fs::write(&path, file("make")).unwrap();
    let target = ReviewTarget {
        kind: "permission-overlay".into(),
        project_id: Some("p".into()),
        id: "permissions.json".into(),
    };
    let first = review.review(&target).await.unwrap();
    assert_eq!(first["state"], "needs_review", "{first}");
    assert_eq!(
        first["items"][0]["text"],
        "Allows every call without asking"
    );
    assert_eq!(first["items"][0]["broad"], true);
    assert_eq!(first["items"][1]["text"], "Allows `make` without asking");
    assert_eq!(first["items"][1]["short"], "Allows make");

    assert!(review.decide(&target, "sha256:00", true).await.is_err());
    let digest = first["digest"].as_str().unwrap();
    let trusted = review.decide(&target, digest, true).await.unwrap();
    assert_eq!(trusted["state"], "trusted");

    std::fs::write(&path, file("make test")).unwrap();
    let changed = review.review(&target).await.unwrap();
    assert_eq!(changed["changedSinceDecision"], true);
    assert_eq!(changed["items"][0]["new"], false);
    assert_eq!(changed["items"][1]["new"], true);
}
