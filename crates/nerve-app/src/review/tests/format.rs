use serde_json::json;

use super::*;

const NOW: &str = "2026-11-26T12:00:00Z";

fn now() -> i64 {
    DateTime::parse_from_rfc3339(NOW)
        .unwrap()
        .timestamp_millis()
}

fn review(state: &str, changed: bool, at: Option<&str>) -> Detail {
    let mut value = json!({
        "target": { "kind": "skill", "scope": "user", "id": "a" },
        "name": "a", "kindLabel": "Skill", "state": state,
        "changedSinceDecision": changed,
        "items": [], "sources": [], "digest": "sha256:a",
    });
    if let Some(at) = at {
        value["changedAt"] = json!(at);
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn broad_items_come_first_then_new_ones() {
    let item = |text: &str, broad: bool, new: bool| -> Item {
        serde_json::from_value(json!({ "text": text, "short": text, "broad": broad, "new": new }))
            .unwrap()
    };
    let items = [
        item("plain", false, false),
        item("new", false, true),
        item("broad", true, false),
        item("broad new", true, true),
    ];
    let order: Vec<_> = ordered_items(&items)
        .iter()
        .map(|i| i.text.as_str())
        .collect();
    assert_eq!(order, ["broad new", "broad", "new", "plain"]);
}

#[test]
fn the_change_line_says_who_changed_it_and_when() {
    let at = Some("2026-11-26T11:58:00Z");
    assert_eq!(
        change_line(&review("needs_review", true, at), now()).as_deref(),
        Some("Changed outside Nerve's settings · 2 min ago")
    );
    assert_eq!(
        change_line(&review("needs_review", false, None), now()).as_deref(),
        Some("Added outside Nerve's settings")
    );
    assert_eq!(change_line(&review("trusted", false, None), now()), None);
    assert_eq!(
        time_ago("2026-11-26T11:59:50Z", now()).as_deref(),
        Some("just now")
    );
    assert_eq!(
        time_ago("2026-11-26T09:00:00Z", now()).as_deref(),
        Some("3 h ago")
    );
    assert_eq!(kind_line(&review("trusted", false, None)), "Skill · User");
}

#[test]
fn daemon_sentences_render_code_spans() {
    assert_eq!(
        code_spans("Runs `pnpm test` and <b>x</b>"),
        [
            ("Runs ", false),
            ("pnpm test", true),
            (" and <b>x</b>", false)
        ]
    );
    assert_eq!(code_spans("a ` b"), [("a ` b", false)]);
    assert_eq!(code_spans("a `` b"), [("a `` b", false)]);
}
