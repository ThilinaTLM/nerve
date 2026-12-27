use super::*;
use serde_json::json;

#[test]
fn long_text_says_how_much_is_missing() {
    let event = json!({ "type": "user_message", "payload": { "text": "abcdef" } });
    assert_eq!(
        lines(&event, 4),
        ["user        abcd… [2 more characters; --full]"]
    );
}

#[test]
fn a_failed_run_gives_its_reason() {
    let event = json!({ "type": "system_event", "payload": { "subtype": "execution_state",
        "transition": "failed", "failure": { "message": "no credit" } } });
    assert!(lines(&event, SHORT)[0].contains("no credit"));
}
