//! `runtime/core-lifecycle.test.ts`: shutdown, cancellation and restart. The reference's
//! rejected process adoption has no counterpart: adoption is an engine method, not a port,
//! and a background result that arrives after a cancellation is covered below.

use super::fakes::{Harness, eventually, response, text, tool_call};
use crate::Change;
use crate::ports::PortError;
use nerve_contracts::{ConversationStatus, LiveDelta, ToolCall, ToolCallState, ToolProgress};
use serde_json::{Value, json};
use std::time::Duration;

fn calls(blocks: &[(&str, &str, Value)]) -> Value {
    let blocks: Vec<Value> = blocks
        .iter()
        .map(|(id, name, arguments)| {
            json!({ "type": "toolCall", "id": id, "name": name, "arguments": arguments })
        })
        .collect();
    response(blocks.into())
}

async fn rows(h: &Harness, id: &str) -> Vec<ToolCall> {
    h.engine.snapshot(id).await.unwrap().tool_calls
}

async fn states(h: &Harness, id: &str) -> Vec<String> {
    let mut states: Vec<String> = rows(h, id)
        .await
        .iter()
        .map(|call| {
            let state = serde_json::to_value(call.state).unwrap();
            state.as_str().unwrap().to_owned()
        })
        .collect();
    states.sort();
    states
}

async fn responses(h: &Harness, id: &str) -> Vec<Value> {
    h.payloads(id, "tool_call_response").await
}

/// The progress updates published so far.
fn progress(h: &Harness) -> usize {
    let changes = h.fakes.changes.lock().unwrap();
    changes
        .iter()
        .filter(|change| {
            matches!(
                change,
                Change::Live {
                    delta: LiveDelta::ToolProgress { .. },
                    ..
                }
            )
        })
        .count()
}

fn report_progress(h: &Harness) {
    let sinks = h.fakes.knobs().sinks.clone();
    for sink in sinks {
        sink(ToolProgress {
            chunk: "late progress".into(),
            stream: None,
        });
    }
}

#[tokio::test]
async fn shutdown_preserves_executions_and_interactions_for_recovery() {
    let mut h = Harness::new().await;
    {
        let mut knobs = h.fakes.knobs();
        knobs.tools = vec!["write", "bash"];
        knobs.hold = true;
        knobs.replay_safe = false;
    }
    h.fakes.approval.lock().unwrap().push("write".into());
    let tools = h.conversation().await;
    h.respond(calls(&[
        ("write", "write", json!({ "path": "pending.txt" })),
        (
            "question",
            "ask_user",
            json!({ "question": "Which option?" }),
        ),
        ("first", "bash", json!({ "command": "late success" })),
        ("second", "bash", json!({ "command": "late failure" })),
    ]));
    h.prompt(&tools, "input_tools", "Use tools").await;
    let expected = ["awaiting_approval", "awaiting_input", "running", "running"];
    eventually!(states(&h, &tools).await == expected);
    let model = h.conversation().await;
    h.prompt(&model, "input_model", "Stream until stopped")
        .await;
    eventually!(h.fakes.requests.lock().unwrap().len() == 2);
    let before_rows = rows(&h, &tools).await;
    let before_tools = h.events(&tools).await;
    let before_model = h.events(&model).await;

    h.shutdown().await;
    // The workers were told to end; nothing they did reached the database.
    h.fakes.finish_executions();
    assert_eq!(h.events(&tools).await.len(), before_tools.len());
    assert_eq!(h.events(&model).await.len(), before_model.len());

    h.restart().await;
    assert_eq!(
        states(&h, &tools).await,
        ["awaiting_approval", "awaiting_input"]
    );
    let responses = responses(&h, &tools).await;
    assert_eq!(responses.len(), 2);
    for response in &responses {
        let running = before_rows
            .iter()
            .find(|row| response["toolCallId"] == row.id.as_str())
            .unwrap();
        assert_eq!(
            response["startedAt"],
            serde_json::to_value(running).unwrap()["updatedAt"]
        );
        assert_eq!(response["outcome"], "indeterminate");
    }
    let snapshot = h.engine.snapshot(&tools).await.unwrap();
    assert_eq!(snapshot.conversation.status, ConversationStatus::Waiting);
    let snapshot = h.engine.snapshot(&model).await.unwrap();
    assert_eq!(
        snapshot.conversation.status,
        ConversationStatus::Interrupted
    );
    assert!(!snapshot.conversation.paused);
    assert_eq!(h.fakes.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn shutdown_does_not_wait_for_a_tool_that_ignores_cancellation() {
    let mut h = Harness::new().await;
    {
        let mut knobs = h.fakes.knobs();
        knobs.hold = true;
        knobs.stubborn = true;
        knobs.replay_safe = false;
    }
    let id = h.conversation().await;
    h.respond(tool_call("call", "echo", json!({ "text": "a" })));
    h.prompt(&id, "input", "go").await;
    eventually!(h.fakes.dispatches() == 1);
    tokio::time::timeout(Duration::from_secs(5), h.shutdown())
        .await
        .expect("shutdown hangs on the tool");
    let before = h.events(&id).await.len();
    h.fakes.finish_executions();
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(h.events(&id).await.len(), before);
    h.respond(text("done"));
    h.restart().await;
    let responses = responses(&h, &id).await;
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["outcome"], "indeterminate");
}

#[tokio::test]
async fn an_approval_is_acknowledged_before_execution_and_its_failure_recorded() {
    let h = Harness::new().await;
    h.fakes.knobs().hold = true;
    h.fakes.approval.lock().unwrap().push("bash".into());
    let id = h.conversation().await;
    let call = h.command(&id, "bash", "long command").await;
    let row = h.call(&call).await.unwrap();
    assert_eq!(row.state, ToolCallState::AwaitingApproval);
    let resolution = json!({ "kind": "approval", "decision": "approve" });
    h.resolve(&call, "resolution_test", resolution.clone())
        .await
        .unwrap();
    let stored = serde_json::to_value(h.call(&call).await.unwrap()).unwrap();
    assert_eq!(
        stored["interaction"]["resolutionRequestId"],
        "resolution_test"
    );
    h.resolve(&call, "resolution_test", resolution)
        .await
        .unwrap();
    eventually!(h.fakes.dispatches() == 1);
    let running = serde_json::to_value(h.call(&call).await.unwrap()).unwrap();
    assert_eq!(running["state"], "running");
    report_progress(&h);
    let after = serde_json::to_value(h.call(&call).await.unwrap()).unwrap();
    assert_eq!(after["updatedAt"], running["updatedAt"]);
    assert!(!running["supervision"]["approval"].is_null());
    assert_eq!(
        running["interaction"]["resolutionRequestId"],
        "resolution_test"
    );

    h.fakes.knobs().tool_error = Some(PortError::new("Approved execution failed"));
    h.fakes.finish_executions();
    eventually!(!responses(&h, &id).await.is_empty());
    let response = responses(&h, &id).await.remove(0);
    assert_eq!(response["outcome"], "failed");
    assert_eq!(response["startedAt"], running["updatedAt"]);
    assert_eq!(response["supervision"]["decision"], "approval");
    assert_eq!(
        response["supervision"]["approval"],
        running["supervision"]["approval"]
    );
    assert_eq!(response["resolutionRequestId"], "resolution_test");
    eventually!(h.call(&call).await.is_none());
    assert_eq!(h.fakes.dispatches(), 1);
}

#[tokio::test]
async fn stop_and_force_push_own_cancellation_despite_uncooperative_workers() {
    for action in ["stop", "forcePush"] {
        let h = Harness::new().await;
        {
            let mut knobs = h.fakes.knobs();
            knobs.tools = vec!["write", "bash"];
            knobs.hold = true;
            knobs.stubborn = true;
        }
        h.fakes.approval.lock().unwrap().push("write".into());
        let id = h.conversation().await;
        h.respond(calls(&[
            ("approval", "write", json!({ "path": "pending.txt" })),
            (
                "question",
                "ask_user",
                json!({ "question": "Which option?" }),
            ),
            ("success", "bash", json!({ "command": "success" })),
            ("failure", "bash", json!({ "command": "failure" })),
            ("ack", "bash", json!({ "command": "ack" })),
            (
                "background",
                "bash",
                json!({ "command": "background", "background": true }),
            ),
        ]));
        h.prompt(&id, "input_cancel", "Use tools").await;
        eventually!(h.fakes.dispatches() == 4);
        eventually!(
            states(&h, &id)
                .await
                .iter()
                .filter(|state| state.starts_with("awaiting_"))
                .count()
                == 2
        );
        match action {
            "stop" => h.engine.stop(&id).await.unwrap(),
            _ => h.engine.force_push(&id).await.unwrap(),
        }
        assert!(rows(&h, &id).await.is_empty(), "{action}");
        let settled = responses(&h, &id).await;
        assert_eq!(settled.len(), 6);
        let mut ids: Vec<&str> = settled
            .iter()
            .map(|response| response["toolCallId"].as_str().unwrap())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 6);
        for response in &settled {
            assert_eq!(response["outcome"], "cancelled");
            assert_eq!(
                response.get("startedAt").is_some(),
                response["toolName"] != "write"
            );
            let said = response["agentProjection"].to_string();
            assert!(said.contains("Effects already performed are not undone."));
            let why = if action == "stop" {
                "cancelled by the user"
            } else {
                "cancelled for a replacement prompt"
            };
            assert!(said.contains(why), "{said}");
        }
        report_progress(&h);
        h.fakes.finish_executions();
        // The late background process is ended.
        eventually!(*h.fakes.exit.borrow() == Some(130));
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(progress(&h), 0);
        assert_eq!(responses(&h, &id).await, settled);
    }
}

#[tokio::test]
async fn stop_keeps_a_completion_whose_settlement_already_began() {
    let h = Harness::new().await;
    h.fakes.knobs().hold_projection = true;
    let id = h.conversation().await;
    let call = h.insert_command(&id, "bash", "command").await;
    let (engine, calls) = (h.engine.clone(), vec![call]);
    let submission = tokio::spawn(async move { engine.start_calls(&calls).await });
    eventually!(h.fakes.knobs().projections > 0);
    let (engine, key) = (h.engine.clone(), id.clone());
    let stopped = tokio::spawn(async move { engine.stop(&key).await });
    tokio::time::sleep(Duration::from_millis(20)).await;
    h.fakes.knobs().hold_projection = false;
    h.fakes.finish_executions();
    submission.await.unwrap().unwrap();
    stopped.await.unwrap().unwrap();
    let responses = responses(&h, &id).await;
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["outcome"], "completed");
    assert!(rows(&h, &id).await.is_empty());
}

#[tokio::test]
async fn restart_wakes_an_idle_parent_of_an_interrupted_sub_agent() {
    let mut h = Harness::new().await;
    // Created first, so recovery meets the parent before the child.
    let parent = h.conversation().await;
    let child = h.child(&parent).await;
    h.fakes.knobs().mute = Some(child.clone());
    let input = serde_json::from_value(json!({
        "conversationId": child, "inputId": "input_child", "text": "Work",
        "source": "parent_conversation", "senderConversationId": parent,
    }))
    .unwrap();
    h.engine.submit_input(input).await.unwrap();
    eventually!(h.fakes.requests.lock().unwrap().len() == 1);
    h.respond(text("Noted"));
    h.restart().await;
    eventually!(!h.payloads(&parent, "assistant_message").await.is_empty());
    assert_eq!(h.fakes.requests.lock().unwrap().len(), 2);
    let notices = h.payloads(&parent, "system_event").await;
    assert!(
        notices
            .iter()
            .any(|event| event["subtype"] == "task_result")
    );
}

#[tokio::test]
async fn a_tool_stopped_before_a_crash_does_not_run_again() {
    for admitting in [true, false] {
        let mut h = Harness::new().await;
        {
            let mut knobs = h.fakes.knobs();
            knobs.hold_admission = admitting;
            knobs.hold = !admitting;
            knobs.replay_safe = !admitting;
        }
        let id = h.conversation().await;
        h.respond(tool_call("call", "echo", json!({ "text": "a" })));
        h.prompt(&id, "input_stop", "Read it").await;
        if admitting {
            eventually!(h.fakes.knobs().admissions == 1);
        } else {
            eventually!(h.fakes.dispatches() == 1);
        }
        // The cancelled response never reaches disk: the crash window.
        h.fakes.knobs().projection_error = Some("disk".into());
        let _ = h.engine.stop(&id).await;
        {
            let mut knobs = h.fakes.knobs();
            knobs.hold_admission = false;
            knobs.hold = false;
        }
        h.fakes.finish_executions();
        h.shutdown().await;
        h.fakes.knobs().projection_error = None;
        let dispatched = h.fakes.dispatches();
        h.restart().await;
        assert_eq!(h.fakes.dispatches(), dispatched);
        let responses = responses(&h, &id).await;
        assert_eq!(responses.len(), 1, "admitting: {admitting}");
        assert_eq!(responses[0]["outcome"], "cancelled");
        let history = h.history(&id).await;
        let transitions: Vec<&String> = history
            .iter()
            .filter(|name| ["started", "cancelled", "completed", "failed"].contains(&name.as_str()))
            .collect();
        assert_eq!(transitions, ["started", "cancelled"]);
        assert!(rows(&h, &id).await.is_empty());
    }
}

async fn limited(model_runs: usize, parallel_tools: usize) -> Harness {
    let mut h = Harness::new().await;
    h.fakes.knobs().limits = crate::Limits {
        model_runs,
        parallel_tools,
    };
    h.restart().await;
    h.fakes.knobs().hold = true;
    h
}

fn echoes(count: usize) -> Value {
    let ids: Vec<String> = (0..count).map(|index| format!("call_{index}")).collect();
    let blocks: Vec<_> = ids
        .iter()
        .map(|id| (id.as_str(), "echo", json!({ "text": id })))
        .collect();
    calls(&blocks)
}

#[tokio::test]
async fn tools_over_the_limit_wait_without_looking_started() {
    let h = limited(10, 2).await;
    let id = h.conversation().await;
    h.respond(echoes(3));
    h.prompt(&id, "input", "Go").await;
    eventually!(states(&h, &id).await == ["running", "running", "supervising"]);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(h.fakes.dispatches(), 2);
    // Another conversation has its own slots.
    let other = h.conversation().await;
    h.respond(echoes(1));
    h.prompt(&other, "input_other", "Go").await;
    eventually!(h.fakes.dispatches() == 3);
    h.respond(text("done"));
    h.respond(text("done"));
    h.fakes.knobs().hold = false;
    h.fakes.finish_executions();
    eventually!(responses(&h, &id).await.len() == 3);
    assert_eq!(h.fakes.dispatches(), 4);
}

#[tokio::test]
async fn a_waiting_tool_still_asks_for_approval_and_can_be_stopped() {
    let h = limited(10, 1).await;
    h.fakes.knobs().tools = vec!["echo", "write"];
    h.fakes.approval.lock().unwrap().push("write".into());
    let id = h.conversation().await;
    h.respond(calls(&[
        ("first", "echo", json!({ "text": "a" })),
        ("second", "echo", json!({ "text": "b" })),
        ("third", "write", json!({ "path": "c" })),
    ]));
    h.prompt(&id, "input", "Go").await;
    eventually!(states(&h, &id).await == ["awaiting_approval", "running", "supervising"]);
    h.engine.stop(&id).await.unwrap();
    assert!(rows(&h, &id).await.is_empty());
    assert_eq!(h.fakes.dispatches(), 1);
}

#[tokio::test]
async fn a_run_over_the_limit_waits_until_another_turn_ends_or_waits_for_the_user() {
    let h = limited(1, 4).await;
    let first = h.conversation().await;
    h.respond(echoes(1));
    h.prompt(&first, "input_1", "Go").await;
    eventually!(h.fakes.dispatches() == 1);
    let second = h.conversation().await;
    h.prompt(&second, "input_2", "Go").await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(h.fakes.requests.lock().unwrap().len(), 1);
    // The freed slot goes to the run that waited; its question frees it again.
    h.respond(calls(&[(
        "question",
        "ask_user",
        json!({ "question": "Which?" }),
    )]));
    h.respond(text("done"));
    h.fakes.finish_executions();
    eventually!(states(&h, &second).await == ["awaiting_input"]);
    eventually!(
        h.engine.snapshot(&first).await.unwrap().conversation.status == ConversationStatus::Idle
    );
}
