use super::*;

fn arguments(turn: &str, text: &str) -> LiveDelta {
    serde_json::from_value(serde_json::json!({
        "type": "tool_call_arguments",
        "turnId": turn,
        "contentIndex": 0,
        "providerCallId": "call",
        "name": "bash",
        "partialArgsText": text,
    }))
    .unwrap()
}

#[tokio::test]
async fn an_answered_turn_sends_its_latest_preview_first_and_takes_no_more() {
    let mut previews = Previews::default();
    previews.snapshot("conv", arguments("turn_1", "{")).unwrap();
    previews
        .snapshot("conv", arguments("turn_1", "{}"))
        .unwrap();

    let last = previews.answered("conv", Some("turn_1"), true);
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].delta, arguments("turn_1", "{}"));

    previews
        .snapshot("conv", arguments("turn_1", "late"))
        .unwrap();
    assert_eq!(previews.deadline(), None);
    previews.snapshot("conv", arguments("turn_2", "{")).unwrap();
    assert_eq!(previews.due().len(), 1);
}

fn call(turn: &str, index: u64, id: &str, text: &str) -> LiveDelta {
    LiveDelta::ToolCallArguments {
        turn_id: turn.into(),
        content_index: index,
        provider_call_id: id.into(),
        name: serde_json::from_value(serde_json::json!("write")).unwrap(),
        partial_args_text: text.into(),
    }
}

/// `conversation:turn:index:text` of what is sent.
fn sent(previews: Vec<Preview>) -> Vec<String> {
    previews
        .into_iter()
        .map(|preview| match preview.delta {
            LiveDelta::ToolCallArguments {
                turn_id,
                content_index,
                partial_args_text,
                ..
            } => format!(
                "{}:{turn_id}:{content_index}:{partial_args_text}",
                preview.conversation_id
            ),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn add(previews: &mut Previews, conversation: &str, turn: &str, text: &str) {
    previews
        .snapshot(conversation, call(turn, 0, "call1", text))
        .unwrap();
}

#[tokio::test]
async fn keeps_the_latest_prefix_of_each_conversation_call_and_turn() {
    let mut previews = Previews::default();
    add(&mut previews, "a", "turn1", "superseded");
    add(&mut previews, "a", "turn1", "latest");
    previews
        .snapshot("a", call("turn1", 1, "call2", "parallel"))
        .unwrap();
    add(&mut previews, "b", "turn1", "other");
    assert_eq!(
        sent(previews.due()),
        ["a:turn1:0:latest", "a:turn1:1:parallel", "b:turn1:0:other"]
    );
    add(&mut previews, "a", "turn1", "old");
    add(&mut previews, "a", "turn2", "new");
    assert_eq!(sent(previews.due()), ["a:turn2:0:new"]);
}

/// A terminal transition and a head change close; a deletion deactivates.
#[tokio::test]
async fn teardown_drops_what_waits_and_refuses_the_rest_of_the_turn() {
    for active in [true, false] {
        let mut previews = Previews::default();
        add(&mut previews, "a", "turn1", "pending");
        previews.invalidate("a", true, active);
        assert!(previews.due().is_empty());
        if active {
            add(&mut previews, "a", "turn1", "stale");
            assert!(previews.due().is_empty());
        }
    }
}

#[tokio::test]
async fn a_retry_accepts_a_fresh_attempt_of_the_same_turn_and_call() {
    let mut previews = Previews::default();
    add(&mut previews, "a", "turn1", "old");
    previews.invalidate("a", false, true);
    add(&mut previews, "a", "turn1", "fresh");
    assert_eq!(sent(previews.due()), ["a:turn1:0:fresh"]);
}

#[tokio::test]
async fn teardown_before_the_first_draft_blocks_late_turns_until_a_start() {
    let mut previews = Previews::default();
    previews.invalidate("a", true, true);
    add(&mut previews, "a", "old-turn", "late");
    assert!(previews.due().is_empty());
    previews.invalidate("a", false, true);
    add(&mut previews, "a", "new-turn", "fresh");
    assert_eq!(sent(previews.due()), ["a:new-turn:0:fresh"]);
}

#[tokio::test]
async fn an_answer_without_a_preview_still_retires_the_turn() {
    let mut previews = Previews::default();
    assert!(previews.answered("a", Some("turn1"), true).is_empty());
    add(&mut previews, "a", "turn1", "stale");
    assert!(previews.due().is_empty());
}
