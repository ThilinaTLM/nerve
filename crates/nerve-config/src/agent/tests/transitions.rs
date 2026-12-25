use super::*;
use crate::agent::testing::{Fixture, fixture};
use crate::fence::Fence;

async fn started() -> (Fixture, ProfileTransitions) {
    let f = fixture().await;
    let document = f.document("coding").await;
    f.service
        .create_conversation("c1", &document, Fence::new())
        .await
        .unwrap();
    let transitions = ProfileTransitions::new(f.service.clone());
    (f, transitions)
}

async fn confirmation(transitions: &ProfileTransitions, name: &str) -> Transition {
    let result = transitions.preview("c1", name).await;
    assert_eq!(result["status"], "ready", "{result}");
    let preview = &result["preview"];
    Transition {
        conversation_id: "c1".into(),
        target_name: name.into(),
        target_digest: preview["targetProfile"]["digest"].as_str().unwrap().into(),
        expected: Expected {
            revision: preview["expectedRevision"].as_u64().unwrap(),
            digest: preview["expectedDigest"].as_str().unwrap().into(),
        },
        plan_approval: false,
        reapply: false,
        choices: Value::Null,
    }
}

#[tokio::test]
async fn a_confirmed_switch_writes_once_and_a_stale_one_asks_again() {
    let (_f, transitions) = started().await;
    let input = confirmation(&transitions, "planning").await;
    let applied = transitions.apply(&input).await.unwrap();
    assert_eq!(applied["status"], "applied", "{applied}");
    assert_eq!(applied["effective"]["appliedProfile"]["name"], "planning");
    assert_eq!(applied["source"]["revision"], 2);

    let stale = transitions.apply(&input).await.unwrap();
    assert_eq!(stale["status"], "refresh_required");
    assert_eq!(stale["reason"], "configuration_changed");
    assert_eq!(stale["preview"]["expectedRevision"], 2);

    let changed = Transition {
        target_digest: format!("sha256:{}", "0".repeat(64)),
        ..confirmation(&transitions, "coding").await
    };
    let result = transitions.apply(&changed).await.unwrap();
    assert_eq!(result["reason"], "target_changed");
}

#[tokio::test]
async fn an_unknown_target_or_choice_is_refused() {
    let (_f, transitions) = started().await;
    let missing = transitions.preview("c1", "absent").await;
    assert_eq!(missing["reason"], "target_unavailable");
    let mut input = confirmation(&transitions, "planning").await;
    input.choices = json!({"permissionRuleSetId": "autonomous"});
    assert!(transitions.apply(&input).await.is_err());
}
