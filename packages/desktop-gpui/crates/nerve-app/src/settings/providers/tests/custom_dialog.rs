use serde_json::json;

use super::*;

#[test]
fn ids_follow_the_name_and_are_checked() {
    assert_eq!(slugify("My Local Server!"), "my-local-server");
    assert_eq!(slugify("  --  "), "");
    assert!(valid_id("ollama-2"));
    assert!(!valid_id("-a"));
    assert!(!valid_id("A"));
    assert!(!valid_id(""));
}

#[test]
fn an_edit_keeps_what_the_form_does_not_know() {
    let stored = json!({
        "id": "local", "displayName": "Old", "api": "pi-messages",
        "baseUrl": "http://a", "headers": {}, "compat": { "a": 1 },
        "later": { "kept": true },
    });
    let form = |compat| Form {
        id: "local",
        name: " New ",
        api: "pi-messages",
        base_url: " http://b ",
        headers: "X-A: one: two\nnot a header\n: nameless\n",
        compat,
    };
    let saved = provider_to_save(Some(&stored), &form("")).unwrap();
    assert_eq!(saved["displayName"], "New");
    assert_eq!(saved["baseUrl"], "http://b");
    assert_eq!(saved["headers"], json!({ "X-A": "one: two" }));
    assert_eq!(saved["later"], json!({ "kept": true }));
    assert_eq!(saved.get("compat"), None);
    assert_eq!(
        provider_to_save(None, &form("{")).unwrap_err(),
        "Compatibility overrides must be valid JSON."
    );
}

#[test]
fn a_new_provider_cannot_take_a_used_id() {
    let taken = [("anthropic".to_string(), "Anthropic".to_string())];
    assert_eq!(
        taken_id("anthropic", &taken).unwrap(),
        "“anthropic” is already used by Anthropic. Choose another id."
    );
    assert_eq!(taken_id("anthropic-proxy", &taken), None);
}
