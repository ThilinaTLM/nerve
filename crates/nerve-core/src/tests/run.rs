//! A prompt through model, tools and settlement.

use super::fakes::{Harness, text, tool_call};
use nerve_contracts::{ConversationStatus, InteractionResolveParams, ToolCallState};
use serde_json::json;

fn idle(snapshot: &nerve_contracts::ConversationSnapshot) -> bool {
    snapshot.conversation.status == ConversationStatus::Idle && snapshot.queue.is_empty()
}

#[tokio::test]
async fn runs_a_tool_call_and_completes() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.respond(tool_call("call", "echo", json!({ "text": "hello" })));
    harness.respond(text("done"));
    harness.prompt(&id, "input", "go").await;
    let snapshot = harness.until(&id, |s| idle(s) && s.last_sequence > 1).await;

    assert!(snapshot.tool_calls.is_empty());
    assert_eq!(
        harness.history(&id).await,
        [
            "started",
            "user_message",
            "assistant_message",
            "tool_call_response",
            "assistant_message",
            "completed",
        ]
    );
    let requests = harness.fakes.requests.lock().unwrap();
    let roles: Vec<_> = requests[1]
        .messages
        .iter()
        .map(|message| message["role"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(roles, ["user", "assistant", "toolResult"]);
}

#[tokio::test]
async fn waits_for_an_approval_and_continues() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.fakes.approval.lock().unwrap().push("echo".into());
    harness.respond(tool_call("call", "echo", json!({ "text": "hello" })));
    harness.respond(text("done"));
    harness.prompt(&id, "input", "go").await;
    let waiting = harness
        .until(&id, |s| {
            s.tool_calls
                .first()
                .is_some_and(|call| call.state == ToolCallState::AwaitingApproval)
        })
        .await;
    assert_eq!(waiting.conversation.status, ConversationStatus::Waiting);

    let params: InteractionResolveParams = serde_json::from_value(json!({
        "toolCallId": waiting.tool_calls[0].id,
        "resolutionRequestId": "request",
        "resolution": { "kind": "approval", "decision": "approve" },
    }))
    .unwrap();
    harness
        .engine
        .resolve_interaction(params.clone())
        .await
        .unwrap();
    harness.until(&id, idle).await;
    assert_eq!(
        harness.history(&id).await.last().map(String::as_str),
        Some("completed")
    );
    // A repeated resolution of a settled call is accepted.
    harness.engine.resolve_interaction(params).await.unwrap();
}

#[tokio::test]
async fn stop_cancels_the_run_and_its_waiting_call() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.respond(tool_call(
        "call",
        "ask_user",
        json!({ "question": "Which?" }),
    ));
    harness.prompt(&id, "input", "go").await;
    harness
        .until(&id, |s| {
            s.tool_calls
                .first()
                .is_some_and(|call| call.state == ToolCallState::AwaitingInput)
        })
        .await;
    harness.engine.stop(&id).await.unwrap();
    let stopped = harness.until(&id, |s| s.tool_calls.is_empty()).await;
    assert!(stopped.conversation.paused);
    assert_eq!(stopped.conversation.status, ConversationStatus::Idle);
    let history = harness.history(&id).await;
    assert!(history.contains(&"cancelled".to_owned()), "{history:?}");
    assert!(
        history.contains(&"tool_call_response".to_owned()),
        "{history:?}"
    );
}

#[tokio::test]
async fn a_denied_call_is_not_dispatched_and_the_run_goes_on() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.fakes.approval.lock().unwrap().push("echo".into());
    harness.respond(tool_call("call", "echo", json!({ "text": "hello" })));
    harness.respond(text("understood"));
    harness.prompt(&id, "input", "go").await;
    let waiting = harness
        .until(&id, |s| {
            s.tool_calls
                .first()
                .is_some_and(|call| call.state == ToolCallState::AwaitingApproval)
        })
        .await;
    let params = serde_json::from_value(json!({
        "toolCallId": waiting.tool_calls[0].id,
        "resolutionRequestId": "request",
        "resolution": { "kind": "approval", "decision": "deny" },
    }))
    .unwrap();
    harness.engine.resolve_interaction(params).await.unwrap();
    harness.until(&id, idle).await;
    let dispatched = harness
        .fakes
        .dispatched
        .load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(dispatched, 0);
    assert_eq!(harness.fakes.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn retrying_a_response_and_force_pushing_replace_the_request() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.prompt(&id, "one", "go").await;
    let requests = || harness.fakes.requests.lock().unwrap().len();
    harness.until(&id, |_| requests() == 1).await;
    harness.engine.retry_response(&id);
    harness.until(&id, |_| requests() == 2).await;

    harness.prompt(&id, "two", "instead").await;
    harness.engine.force_push(&id).await.unwrap();
    harness.until(&id, |_| requests() == 3).await;
    harness.respond(text("done"));
    harness.until(&id, idle).await;
    let history = harness.history(&id).await;
    assert_eq!(
        history,
        [
            "started",
            "user_message",
            "cancelled",
            "started",
            "user_message",
            "assistant_message",
            "completed",
        ]
    );
}
