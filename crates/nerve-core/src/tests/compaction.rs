//! Planning, budgets and a manual compaction end to end.

use super::fakes::{Harness, text};
use crate::compaction::{plan, policy, summary};
use nerve_contracts::{CompactionOperationStatus, ConversationStatus};
use serde_json::{Value, json};

#[test]
fn should_compact_honors_the_settings() {
    let model = json!({ "contextWindow": 100_000 });
    let custom = json!({ "auto": true, "profile": "custom", "customTriggerPercent": 60 });
    let with = |key: &str, value: Value| {
        let mut settings = custom.clone();
        settings[key] = value;
        settings
    };
    assert!(policy::should_compact(85_000, &model, &json!({})));
    assert!(policy::should_compact(65_000, &model, &custom));
    let conservative = with("profile", json!("conservative"));
    assert!(!policy::should_compact(85_000, &model, &conservative));
    assert!(!policy::should_compact(
        99_000,
        &model,
        &with("auto", json!(false))
    ));
}

fn user(size: usize) -> Value {
    json!({ "role": "user", "content": "x".repeat(size) })
}

fn calls(id: &str) -> Value {
    json!({
        "role": "assistant",
        "stopReason": "toolUse",
        "content": [{ "type": "toolCall", "id": id, "name": "echo", "arguments": {} }],
    })
}

fn result(id: &str, size: usize) -> Value {
    json!({
        "role": "toolResult",
        "toolCallId": id,
        "toolName": "echo",
        "content": [{ "type": "text", "text": "y".repeat(size) }],
    })
}

#[test]
fn a_cut_never_splits_a_tool_exchange() {
    let history = [user(400), calls("a"), result("a", 400), user(400)];
    assert_eq!(plan::cut_point(&history, 1).unwrap(), Some(3));
    // The result alone exceeds the budget: its call stays with it.
    assert_eq!(plan::cut_point(&history[..3], 1).unwrap(), Some(1));
    // A call without its result forbids any cut.
    assert_eq!(plan::cut_point(&history[..2], 1).unwrap(), None);
    assert!(plan::cut_point(&history[2..], 1).is_err());
}

#[test]
fn summaries_need_every_heading_once_in_order() {
    let budget = summary::budget(8_000, None).unwrap();
    assert_eq!((budget.target, budget.ceiling), (3_000, 4_000));
    assert!(summary::budget(600, None).is_err());
    let complete: String = summary::REQUIRED_HEADINGS
        .iter()
        .map(|heading| format!("## {heading}\r\nx\n"))
        .collect();
    assert!(summary::defects(&complete, 4_000, None).is_empty());
    assert_eq!(
        summary::defects("## Goal\n", 4_000, Some("length")),
        [
            "completion was truncated",
            "use each required heading exactly once, in order",
            "empty section at position 1",
        ]
    );
}

#[test]
fn long_results_keep_their_path_references() {
    let long = format!("{} see /tmp/a/b.log", "z".repeat(3_000));
    let messages = [
        calls("a"),
        json!({
            "role": "toolResult", "toolCallId": "a", "toolName": "echo",
            "content": [{ "type": "text", "text": long }],
        }),
    ];
    let text = summary::serialize_conversation(&messages);
    assert!(text.contains("outcome=success"), "{text}");
    assert!(text.ends_with("[Path/artifact references from full evidence]\n/tmp/a/b.log"));
}

#[tokio::test]
async fn a_manual_compaction_appends_a_checkpoint() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.respond(text("first answer"));
    harness.prompt(&id, "one", &"a".repeat(48_000)).await;
    harness.until(&id, |s| s.last_sequence >= 4).await;
    harness.respond(text("second answer"));
    harness.prompt(&id, "two", "more").await;
    harness
        .until(&id, |s| {
            s.last_sequence >= 8 && s.conversation.status == ConversationStatus::Idle
        })
        .await;
    let checkpoint: String = summary::REQUIRED_HEADINGS
        .iter()
        .map(|heading| format!("## {heading}\nx\n"))
        .collect();
    harness.respond(text("not a checkpoint"));
    harness.respond(text(&checkpoint));
    harness.engine.compact(&id).await.unwrap();
    let done = harness
        .until(&id, |s| {
            s.compaction
                .as_ref()
                .and_then(Option::as_ref)
                .is_some_and(|operation| operation.status == CompactionOperationStatus::Completed)
        })
        .await;
    assert_eq!(done.last_sequence, 9);
    assert_eq!(
        harness.history(&id).await.last().map(String::as_str),
        Some("compaction")
    );
    let requests = harness.fakes.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[2].max_tokens, Some(6_400));
}
