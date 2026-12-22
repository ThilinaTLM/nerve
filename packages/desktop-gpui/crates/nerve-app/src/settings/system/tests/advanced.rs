use serde_json::json;

use super::*;

#[test]
fn only_allowed_values_are_saved() {
    assert_eq!(parse(PORT, " 8080 "), Some(json!(8080)));
    assert_eq!(parse(PORT, "0"), None);
    assert_eq!(parse(PORT, "70000"), None);
    assert_eq!(parse(HEAP, "100"), None);
    assert_eq!(parse(RETENTION, "1.5"), None);
    assert_eq!(parse(HOST, "  "), None);
    assert_eq!(parse(HOST, "0.0.0.0"), Some(json!("0.0.0.0")));
}

#[test]
fn log_settings_are_saved_through_logging() {
    assert_eq!(
        patch(RETENTION.key, RETENTION.logging, json!(7)),
        json!({ "logging": { "retentionDays": 7 } })
    );
    assert_eq!(
        patch(PORT.key, PORT.logging, json!(8080)),
        json!({ "application": { "network": { "port": 8080 } } })
    );
}
