use gpui::TestAppContext;
use nerve_client::contracts::ConversationEvent;
use serde_json::json;

use super::*;
use crate::transcript::Transcript;

/// A call that a restart left with an unknown outcome.
fn unknown_call(sequence: u64, previous: Option<&str>) -> ConversationEvent {
    serde_json::from_value(json!({
        "id": format!("evt_{sequence}"), "conversationId": "conv_1", "sequence": sequence,
        "previousEventId": previous, "turnId": "turn_1", "inputId": null,
        "createdAt": "2026-12-29T10:00:00.000Z", "type": "tool_call_response",
        "llmRepresentation": "tool_result",
        "payload": {
            "arguments": { "command": "ls" }, "assetIds": [], "assistantEventId": null,
            "contentIndex": null, "origin": "user", "outcome": "indeterminate",
            "providerCallId": null, "resolutionRequestId": null, "supervision": null,
            "interactionResolution": null, "toolCallId": format!("call_{sequence}"),
            "toolName": "bash",
            "userProjection": { "argsPreview": "ls", "resultPreview": { "text": "" } },
        },
    }))
    .expect("a valid event")
}

#[gpui::test]
fn a_dismissed_recovery_banner_returns_for_a_new_call_and_on_reopening(cx: &mut TestAppContext) {
    let mut transcript = Transcript::new(Vec::new(), None);
    transcript.append(unknown_call(1, None));
    let conversation = cx.new(|cx| Conversation::with_transcript("conv_1".into(), transcript, cx));
    let view = cx.new(|cx| TranscriptView::new(conversation.clone(), cx));
    let shown = |view: &Entity<TranscriptView>, cx: &TestAppContext| {
        view.read_with(cx, |view, _| view.unknown_outcomes)
    };
    assert_eq!(shown(&view, cx), 1);

    view.update(cx, |view, cx| view.dismiss_recovery(cx));
    assert_eq!(shown(&view, cx), 0);

    let model = conversation.read_with(cx, |c, _| c.transcript.clone());
    model.update(cx, |model, cx| {
        model.change(cx, |t| t.append(unknown_call(2, Some("evt_1"))));
    });
    cx.run_until_parked();
    assert_eq!(shown(&view, cx), 1, "only the new call");

    let reopened = cx.new(|cx| TranscriptView::new(conversation, cx));
    assert_eq!(shown(&reopened, cx), 2);
}
