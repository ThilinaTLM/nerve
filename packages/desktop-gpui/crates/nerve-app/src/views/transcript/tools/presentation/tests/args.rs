use serde_json::json;

use super::*;

fn streamed(text: &str) -> ArgSource {
    ArgSource::new(None, Some(text), &Value::Null)
}

#[test]
fn prefers_exact_then_streamed_then_preview() {
    let exact = json!({ "path": "exact.ts" });
    let source = ArgSource::new(
        exact.as_object(),
        Some(r#"{"path":"streamed.ts","limit":20}"#),
        &json!({ "path": "preview.ts", "query": "durable query" }),
    );
    assert_eq!(source.string("path").as_deref(), Some("exact.ts"));
    assert_eq!(source.number("limit"), Some(20.));
    assert_eq!(source.string("query").as_deref(), Some("durable query"));
}

#[test]
fn a_preview_can_be_json_text() {
    let source = ArgSource::new(None, None, &json!(r#"{"command":"ls"}"#));
    assert_eq!(source.string("command").as_deref(), Some("ls"));
}

#[test]
fn extracts_scalars_from_malformed_partial_json() {
    let source = streamed(
        r#"{"path":"src/app.ts","content":"one\ntwo","dryRun":true,"limit":15,"unfinished":"#,
    );
    assert_eq!(source.string("path").as_deref(), Some("src/app.ts"));
    assert_eq!(source.string("content").as_deref(), Some("one\ntwo"));
    assert_eq!(source.boolean("dryRun"), Some(true));
    assert_eq!(source.number("limit"), Some(15.));
    assert_eq!(source.value("unfinished"), None);
}

#[test]
fn projects_object_array_entries_from_incomplete_json() {
    let sources = streamed(
        r#"{"tasks":[{"task":"Inspect {server}","label":"Server"},{"task":"Review UI","label":"Cli"#,
    )
    .object_array_sources("tasks", usize::MAX);
    assert_eq!(sources.len(), 2);
    assert_eq!(
        sources[0].string("task").as_deref(),
        Some("Inspect {server}")
    );
    assert_eq!(sources[0].string("label").as_deref(), Some("Server"));
    assert_eq!(sources[1].string("task").as_deref(), Some("Review UI"));
    assert_eq!(sources[1].string("label").as_deref(), Some("Cli"));
}

#[test]
fn does_not_split_partial_objects_on_escaped_quotes_or_nested_braces() {
    let sources = streamed(
        r#"{"tasks":[{"task":"Inspect \"quoted\" {text}","context":{"note":"}"}},{"task":"Second"#,
    )
    .object_array_sources("tasks", usize::MAX);
    assert_eq!(sources.len(), 2);
    assert_eq!(
        sources[0].string("task").as_deref(),
        Some("Inspect \"quoted\" {text}")
    );
    assert_eq!(sources[1].string("task").as_deref(), Some("Second"));
}

#[test]
fn exact_object_arrays_win_over_streamed_fragments() {
    let exact = json!({ "tasks": [{ "task": "Exact A" }, { "task": "Exact B" }] });
    let sources = ArgSource::new(
        exact.as_object(),
        Some(r#"{"tasks":[{"task":"Partial"#),
        &Value::Null,
    )
    .object_array_sources("tasks", usize::MAX);
    let tasks: Vec<_> = sources.iter().map(|s| s.string("task")).collect();
    assert_eq!(tasks, [Some("Exact A".into()), Some("Exact B".into())]);
}

#[test]
fn decodes_escapes_and_withholds_incomplete_unicode_units() {
    for (raw, expected) in [
        (r#"a\"b\\c\n\t\u00e9"#, "a\"b\\c\n\té"),
        ("ok\\", "ok"),
        (r"ok\u00", "ok"),
        (r"ok\ud83d", "ok"),
        (r"ok\ud83d\ude", "ok"),
        (r"ok\ud83d\ude00", "ok😀"),
        ("ok😀", "ok😀"),
    ] {
        let source = streamed(&format!("{{\"content\":\"{raw}"));
        assert_eq!(source.string("content").as_deref(), Some(expected), "{raw}");
        assert_eq!(
            source.string_metrics("content").unwrap().bytes,
            expected.len()
        );
    }
}

#[test]
fn bounds_partial_suffixes_without_losing_line_and_byte_counts() {
    let content = format!("{}😀END", "é\n".repeat(20_000));
    let text = serde_json::to_string(&json!({ "content": content })).unwrap();
    let source = streamed(&text[..text.len() - 2]);
    let value = source.string("content").unwrap();
    assert!(value.chars().count() <= 24_000);
    assert!(value.ends_with("😀END"));
    assert_eq!(
        source.string_metrics("content"),
        Some(StringMetrics {
            lines: 20_001,
            bytes: 60_007
        })
    );
}

#[test]
fn exposes_environment_key_names_without_values() {
    let args = json!({ "env": { "API_TOKEN": "secret-token-value", "SAFE_MODE": "1" } });
    let source = ArgSource::new(args.as_object(), None, &Value::Null);
    assert_eq!(source.object_keys("env"), ["API_TOKEN", "SAFE_MODE"]);
    let entry = source
        .structured_entries(12)
        .into_iter()
        .find(|e| e.key == "env")
        .unwrap();
    assert_eq!(entry.value, "fields: API_TOKEN, SAFE_MODE");
}

#[test]
fn redacts_suspicious_keys_and_token_shaped_values() {
    assert!(is_suspicious_key("api_token"));
    assert!(!is_suspicious_key("path"));
    assert!(is_suspicious_value("Bearer abc.def.ghi"));
    assert_eq!(
        redact_structured_value("password", &json!("hunter2")),
        "[redacted]"
    );
    assert_eq!(
        redact_structured_value("value", &json!("ghp_123456789012345678901234")),
        "[redacted]"
    );
}

#[test]
fn unknown_structured_entries_never_hold_secrets() {
    let args = json!({
        "path": "src/app.ts",
        "authorization": "Bearer secret-token",
        "token": "top-secret",
        "nested": { "password": "hidden", "safe": "field" },
    });
    let entries = ArgSource::new(args.as_object(), None, &Value::Null).structured_entries(12);
    let text = format!("{entries:?}");
    assert!(text.contains("src/app.ts"));
    assert!(!text.contains("secret-token") && !text.contains("top-secret"));
    assert!(text.contains("[redacted]"));
    assert!(text.contains("fields: password, safe"));
}

#[test]
fn string_arrays_stream_with_the_open_final_item() {
    assert_eq!(
        streamed(r#"{"names":["first","seco"#).strings("names"),
        Some(vec!["first".to_string(), "seco".to_string()])
    );
    assert_eq!(
        streamed(r#"{"names":["a\"b","c\u00e9"#).strings("names"),
        Some(vec!["a\"b".to_string(), "cé".to_string()])
    );
}
