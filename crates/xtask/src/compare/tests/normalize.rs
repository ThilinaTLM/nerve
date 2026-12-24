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
