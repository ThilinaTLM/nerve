use super::*;
use serde_json::json;

fn event(value: Value) -> ConversationEvent {
    serde_json::from_value(value).expect("valid event")
}

fn base(id: &str, seq: u64, previous: Option<&str>, kind: &str, payload: Value) -> Value {
    json!({
        "id": id, "conversationId": "conv_1", "sequence": seq, "previousEventId": previous,
        "turnId": "turn_1", "inputId": null, "createdAt": "2026-12-16T10:00:00.000Z",
        "type": kind, "llmRepresentation": if kind == "user_message" { "user" } else if kind == "assistant_message" { "assistant" } else if kind == "tool_call_response" { "tool_result" } else { "none" },
        "payload": payload,
    })
}

fn user(id: &str, seq: u64, previous: Option<&str>, text: &str) -> ConversationEvent {
    event(base(
        id,
        seq,
        previous,
        "user_message",
        json!({ "text": text, "originalText": text, "source": "user", "senderConversationId": null }),
    ))
}

fn assistant(id: &str, seq: u64, previous: &str, content: Value) -> ConversationEvent {
    event(base(
        id,
        seq,
        Some(previous),
        "assistant_message",
        json!({
            "content": content, "api": "x", "provider": "p", "model": "m",
            "usage": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 0,
                       "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
            "stopReason": "toolUse",
        }),
    ))
}

#[test]
fn builds_items_and_matches_tool_results() {
    let history = vec![user("evt_1", 1, None, "hello")];
    let mut transcript = Transcript::new(history, Some("evt_1".into()));
    assert!(transcript.append(assistant(
        "evt_2",
        2,
        "evt_1",
        json!([{ "type": "text", "text": "Looking" }, { "type": "toolCall", "id": "call_1", "name": "bash", "arguments": { "command": "ls -la" } }]),
    )));
    let items = transcript.items();
    assert_eq!(
        items[0],
        Item::User {
            text: "hello".into()
        }
    );
    assert_eq!(
        items[1],
        Item::Text {
            text: "Looking".into(),
            streaming: false
        }
    );
    assert_eq!(
        items[2],
        Item::Tool {
            name: "bash".into(),
            summary: "ls -la".into(),
            status: ToolStatus::Pending
        }
    );
}

#[test]
fn ignores_events_off_the_head_path() {
    let mut transcript = Transcript::new(vec![user("evt_1", 1, None, "a")], Some("evt_1".into()));
    assert!(!transcript.append(user("evt_9", 9, Some("evt_0"), "other branch")));
    assert!(!transcript.append(user("evt_1", 1, None, "duplicate")));
    assert_eq!(transcript.items().len(), 1);
}

#[test]
fn live_text_streams_until_the_stored_message_arrives() {
    let mut transcript = Transcript::new(vec![user("evt_1", 1, None, "hi")], Some("evt_1".into()));
    transcript.apply_live(serde_json::from_value(json!({ "type": "assistant_text", "turnId": "turn_1", "contentIndex": 0, "delta": "Hel" })).unwrap());
    transcript.apply_live(serde_json::from_value(json!({ "type": "assistant_text", "turnId": "turn_1", "contentIndex": 0, "delta": "lo" })).unwrap());
    assert_eq!(
        transcript.items()[1],
        Item::Text {
            text: "Hello".into(),
            streaming: true
        }
    );

    transcript.append(assistant(
        "evt_2",
        2,
        "evt_1",
        json!([{ "type": "text", "text": "Hello" }]),
    ));
    transcript.apply_live(serde_json::from_value(json!({ "type": "assistant_text", "turnId": "turn_1", "contentIndex": 0, "delta": "late" })).unwrap());
    assert_eq!(
        transcript.items(),
        vec![
            Item::User { text: "hi".into() },
            Item::Text {
                text: "Hello".into(),
                streaming: false
            },
        ]
    );
}

#[test]
fn summaries_are_one_line() {
    let args = json!({ "command": "echo a\necho b" });
    assert_eq!(summarize_arguments(args.as_object().unwrap()), "echo a…");
}
