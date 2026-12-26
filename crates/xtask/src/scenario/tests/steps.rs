use serde_json::json;

use super::*;

#[test]
fn partial_matching_and_lookup() {
    let value = json!({ "a": { "b": [{ "c": 1, "d": 2 }, { "c": 3 }] } });
    assert!(matches(&json!({ "a": { "b": [{ "c": 3 }] } }), &value));
    assert!(!matches(&json!({ "a": { "b": [{ "c": 4 }] } }), &value));
    assert_eq!(lookup(&value, "$.a.b.1.c"), Some(&json!(3)));
    assert_eq!(lookup(&value, "a.x"), None);
}
