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
