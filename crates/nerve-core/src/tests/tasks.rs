//! Background commands and sub-agents report to their conversation once.

use super::fakes::{Harness, text, tool_call};
use nerve_contracts::{AsyncBashStatus, ConversationSnapshot, ConversationStatus};
use serde_json::json;

fn settled(snapshot: &ConversationSnapshot) -> bool {
    snapshot.conversation.status == ConversationStatus::Idle
        && snapshot.queue.is_empty()
        && snapshot.tool_calls.is_empty()
}

fn last_prompt(harness: &Harness, request: usize) -> String {
    let requests = harness.fakes.requests.lock().unwrap();
    serde_json::to_string(requests[request].messages.last().unwrap()).unwrap()
}

#[tokio::test]
async fn a_background_command_reports_its_exit() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.respond(tool_call(
        "call",
        "echo",
        json!({ "background": true, "command": "make" }),
    ));
    harness.respond(text("waiting"));
    harness.respond(text("noticed"));
    harness.prompt(&id, "input", "go").await;
    let running = harness
        .until(&id, |s| s.last_sequence >= 6 && settled(s))
        .await;
    assert_eq!(running.async_bash[0].status, AsyncBashStatus::Running);
    harness.fakes.exit.send_replace(Some(0));
    let done = harness
        .until(&id, |s| {
            s.async_bash[0].status == AsyncBashStatus::Completed && s.last_sequence >= 10
        })
        .await;
    assert_eq!(done.async_bash[0].exit_code, Some(0));
    harness.until(&id, settled).await;
    let notice = last_prompt(&harness, 2);
    assert!(notice.contains("make\\ncompleted: building"), "{notice}");
}

#[tokio::test]
async fn stop_cancels_background_commands() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.respond(tool_call(
        "call",
        "echo",
        json!({ "background": true, "command": "serve" }),
    ));
    harness.respond(text("waiting"));
    harness.prompt(&id, "input", "go").await;
    harness
        .until(&id, |s| s.last_sequence >= 6 && settled(s))
        .await;
    harness.engine.stop(&id).await.unwrap();
    let stopped = harness.engine.snapshot(&id).await.unwrap();
    assert_eq!(stopped.async_bash[0].status, AsyncBashStatus::Cancelled);
    // The notice waits for the user.
    assert_eq!(stopped.queue.len(), 1);
}

#[tokio::test]
async fn a_sub_agent_reports_to_its_parent() {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.respond(tool_call(
        "call",
        "subagent_prompt",
        json!({ "assignments": [{ "name": "Scout", "profile": "explore", "prompt": "look" }] }),
    ));
    // The parent's next turn and the child's only turn, in either order.
    harness.respond(text("answer"));
    harness.respond(text("answer"));
    harness.respond(text("thanks"));
    harness.prompt(&id, "input", "delegate").await;
    let done = harness
        .until(&id, |s| {
            settled(s)
                && s.children.len() == 1
                && !s.children[0].pending_work
                && s.last_sequence >= 8
        })
        .await;
    assert_eq!(done.children[0].title, "Scout");
    harness.until(&id, settled).await;
    let requests = harness.fakes.requests.lock().unwrap();
    let all = serde_json::to_string(
        &requests
            .iter()
            .map(|request| &request.messages)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(
        all.contains("Sub-agent \\\"Scout\\\" (explore) completed.\\nanswer"),
        "{all}"
    );
}
