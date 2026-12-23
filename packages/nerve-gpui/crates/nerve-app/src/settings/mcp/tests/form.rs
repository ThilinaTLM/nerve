use serde_json::{Value, json};

use super::*;

fn entry(value: Value) -> Entry {
    value.as_object().expect("an entry").clone()
}

#[test]
fn round_trips_a_stdio_entry_keeping_its_own_enabled() {
    let written = entry(json!({
        "command": "npx", "args": ["-y", "pkg"], "cwd": "/work",
        "env": { "MODE": "dev" }, "timeout": 30, "description": "Docs",
        "enabled": false,
    }));
    let form = form_from_entry("docs", &written, &[]);
    assert_eq!(form.args, "-y\npkg");
    let submission = entry_from_form(&form);
    assert_eq!(submission.name, "docs");
    assert_eq!(submission.entry, written);
    assert!(submission.secrets.is_empty());
}

#[test]
fn writes_a_secret_as_a_reference_and_sends_its_value_separately() {
    let form = FormValues {
        name: "api".into(),
        transport: Transport::Http,
        url: "https://x.test/mcp".into(),
        headers: vec![KeyValue {
            key: "Authorization".into(),
            value: "Bearer t".into(),
            secret: true,
            ..KeyValue::default()
        }],
        ..FormValues::default()
    };
    let submission = entry_from_form(&form);
    assert_eq!(
        Value::Object(submission.entry.clone()),
        json!({
            "type": "http", "url": "https://x.test/mcp",
            "headers": { "Authorization": "${secret:api_Authorization}" },
        })
    );
    assert_eq!(
        Value::Object(submission.secrets.clone()),
        json!({ "api_Authorization": "Bearer t" })
    );
    // Neither the file's text nor anything printed holds the value.
    assert!(!entry_json(&submission.entry).contains("Bearer"));
    assert!(!format!("{form:?} {submission:?}").contains("Bearer"));
}

#[test]
fn keeps_a_stored_secrets_name_and_sends_nothing_while_blank() {
    let form = form_from_entry(
        "renamed",
        &entry(json!({ "command": "x", "env": { "TOKEN": "${secret:old_TOKEN}", "A": "1" } })),
        &[("old_TOKEN".into(), true)],
    );
    assert_eq!(
        form.env[0],
        KeyValue {
            key: "TOKEN".into(),
            value: String::new(),
            secret: true,
            secret_name: Some("old_TOKEN".into()),
            stored: true,
        }
    );
    let submission = entry_from_form(&form);
    assert_eq!(submission.entry["env"]["TOKEN"], "${secret:old_TOKEN}");
    assert!(submission.secrets.is_empty());
    let typed = with_secret_values(form, &entry(json!({ "old_TOKEN": "new" })));
    assert_eq!(
        Value::Object(entry_from_form(&typed).secrets),
        json!({ "old_TOKEN": "new" })
    );
}

#[test]
fn derives_vault_names_from_the_allowed_characters() {
    assert_eq!(secret_name_for("a", "X-Api Key"), "a_X-Api_Key");
}

#[test]
fn names_what_blocks_saving() {
    let mut form = FormValues::default();
    assert!(validate(&form).unwrap().contains("name"));
    form.name = "bad name".into();
    assert!(validate(&form).unwrap().contains("letters"));
    form.name = "ok".into();
    assert!(validate(&form).unwrap().contains("command"));
    form.command = "x".into();
    assert_eq!(validate(&form), None);
    form.timeout = "abc".into();
    assert!(validate(&form).unwrap().contains("seconds"));
    form.timeout = String::new();
    form.env = vec![
        KeyValue {
            key: "A".into(),
            ..KeyValue::default()
        };
        2
    ];
    assert_eq!(validate(&form).unwrap(), "Each variable can be set once.");
}
