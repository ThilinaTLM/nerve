use nerve_contracts::ConversationReference;
use serde_json::{Value, json};

use super::*;

fn reference(patch: Value) -> ConversationReference {
    let mut value = json!({
        "provider": "github", "resourceKey": "github.com/a/b/pull/4", "kind": "pull_request",
        "relationship": "created", "url": "https://github.com/A/B/pull/4",
        "container": "A/B", "identifier": "4",
    });
    for (key, field) in patch.as_object().unwrap() {
        value[key] = field.clone();
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn created_references_match_by_host_owner_and_repository() {
    let created = created_pr_reference(&reference(json!({}))).unwrap();
    assert_eq!(created.number, 4);
    assert!(created.matches("github.com/a/b"));
    assert!(!created.matches("github.com/other/b"));
    assert!(!created.matches("enterprise.example/a/b"));
    let referenced = reference(json!({ "relationship": "referenced" }));
    assert!(created_pr_reference(&referenced).is_none());
    let issue = reference(json!({ "url": "https://github.com/A/B/issues/4" }));
    assert!(created_pr_reference(&issue).is_none());
}
