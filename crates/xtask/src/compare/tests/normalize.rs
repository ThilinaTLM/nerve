use serde_json::json;

use super::*;

#[test]
fn ids_are_numbered_by_first_appearance_and_digests_stay() {
    let mut normalizer = Normalizer::new(vec![("/tmp/run".into(), "<run>".into())], 0);
    let value = json!({
        "a": "conv_01MAMK367VJ10TEPHS9VG117SE in /tmp/run/x at 2026-12-25T01:02:03.004Z",
        "b": ["conv_01MAMK367VJ10TEPHS9VG117SF", "conv_01MAMK367VJ10TEPHS9VG117SE"],
        "createdAt": 1766621000000_u64,
        "digest": "sha256:0f0f",
        "size": 12,
    });
    assert_eq!(
        normalizer.value(&value, "s", &[]),
        json!({
            "a": "<conv#1> in <run>/x at <time>",
            "b": ["<conv#2>", "<conv#1>"],
            "createdAt": "<time>",
            "digest": "sha256:0f0f",
            "size": 12,
        })
    );
}

#[test]
fn rules_ignore_drop_and_reorder_only_what_they_select() {
    let rule = |at: &str, rule: &str| Normalize {
        at: at.into(),
        rule: rule.into(),
        reason: "test".into(),
    };
    let rules = [
        rule("s/*/noise", "ignore"),
        rule("s/list", "unordered"),
        rule("s/gone", "drop"),
    ];
    let mut normalizer = Normalizer::new(Vec::new(), rules.len());
    let value = json!({ "x": { "noise": 1 }, "list": ["b", "a"], "gone": 1, "noise": 2 });
    assert_eq!(
        normalizer.value(&value, "s", &rules),
        json!({ "x": { "noise": "<ignored>" }, "list": ["a", "b"], "noise": 2 })
    );
}

fn summaries(notices: &[(&str, &str, Option<&str>)]) -> Value {
    let notices: Vec<Value> = notices
        .iter()
        .map(|(id, status, model)| {
            let mut summary = serde_json::json!({ "id": id, "status": status });
            if let Some(model) = model {
                summary["model"] = Value::from(*model);
            }
            serde_json::json!({
                "type": "conversation.changed",
                "event": { "data": { "summary": summary } },
            })
        })
        .collect();
    Normalizer::new(Vec::new(), 0).value(
        &Value::Array(notices),
        "events/notice:conversations:conversation.changed",
        &[],
    )
}

#[test]
fn the_moment_a_summary_cache_fills_is_no_difference() {
    let late = summaries(&[
        ("a", "idle", None),
        ("a", "running", None),
        ("b", "idle", Some("m")),
        ("a", "running", Some("m")),
        ("a", "idle", Some("m")),
    ]);
    let early = summaries(&[
        ("a", "idle", None),
        ("a", "running", Some("m")),
        ("a", "idle", Some("m")),
        ("b", "idle", Some("m")),
    ]);
    assert_eq!(late, early);
}

#[test]
fn a_summary_value_that_is_wrong_lost_or_missing_is_a_difference() {
    let expected = summaries(&[("a", "idle", None), ("a", "running", Some("m"))]);
    for other in [
        summaries(&[("a", "idle", None), ("a", "running", None)]),
        summaries(&[("a", "idle", None), ("a", "running", Some("n"))]),
        summaries(&[("a", "idle", Some("m")), ("a", "running", None)]),
        summaries(&[("a", "running", None), ("a", "idle", Some("m"))]),
    ] {
        assert_ne!(expected, other);
    }
}

#[test]
fn a_process_start_is_volatile_but_its_absence_is_not() {
    let read = |value: Value| Normalizer::new(Vec::new(), 0).value(&value, "", &[]);
    assert_eq!(
        read(json!({ "processRef": "linux:1" })),
        read(json!({ "processRef": "linux:2" }))
    );
    assert_ne!(
        read(json!({ "processRef": "linux:1" })),
        read(json!({ "processRef": null }))
    );
}

#[test]
fn the_id_of_an_input_made_from_an_event_is_numbered() {
    let mut normalizer = Normalizer::new(Vec::new(), 0);
    assert_eq!(
        normalizer.text("input_evt_01MARQPDSPWRDE1NJZYEFEFB27 evt_01MARQPDSPWRDE1NJZYEFEFB27"),
        "<input_evt#1> <evt#1>"
    );
}

#[test]
fn tool_call_notices_are_compared_per_call_in_the_order_of_each_call() {
    let read = |steps: &[(&str, &str)]| {
        let notices = steps
            .iter()
            .map(|(id, state)| {
                json!({ "event": { "data": { "toolCall": { "id": id, "state": state } } } })
            })
            .collect();
        Normalizer::new(Vec::new(), 0).value(
            &Value::Array(notices),
            "events/notice:conversations:conversation.toolCall",
            &[],
        )
    };
    let expected = read(&[
        ("a", "asked"),
        ("b", "asked"),
        ("a", "running"),
        ("b", "running"),
    ]);
    assert_eq!(
        expected,
        read(&[
            ("a", "asked"),
            ("a", "running"),
            ("b", "asked"),
            ("b", "running")
        ])
    );
    assert_ne!(
        expected,
        read(&[
            ("a", "running"),
            ("a", "asked"),
            ("b", "asked"),
            ("b", "running")
        ])
    );
    assert_ne!(
        expected,
        read(&[("a", "asked"), ("a", "running"), ("b", "asked")])
    );
}

#[test]
fn elapsed_seconds_are_volatile() {
    let mut normalizer = Normalizer::new(Vec::new(), 0);
    assert_eq!(
        normalizer.text("scout · idle · 4s ago"),
        "scout · idle · <seconds> ago"
    );
}

#[test]
fn joined_pieces_of_a_live_text_are_compared_as_a_whole() {
    let read = |pieces: &[(&str, &str)]| {
        let notices = pieces
            .iter()
            .map(|(call, chunk)| {
                json!({ "event": { "data": { "conversationId": "c", "delta": {
                    "type": "tool_progress",
                    "toolCallId": call,
                    "update": { "chunk": chunk, "stream": "stdout" },
                } } } })
            })
            .collect();
        let rules = [Normalize {
            at: "events/live".into(),
            rule: "join".into(),
            reason: "test".into(),
        }];
        Normalizer::new(Vec::new(), 1).value(&Value::Array(notices), "events/live", &rules)
    };
    assert_eq!(
        read(&[("a", "one two")]),
        read(&[("a", "one "), ("a", "two")])
    );
    assert_ne!(read(&[("a", "one two")]), read(&[("a", "one ")]));
    assert_ne!(
        read(&[("a", "one two")]),
        read(&[("a", "one "), ("b", "two")])
    );
}
