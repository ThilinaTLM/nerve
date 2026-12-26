//! `runtime/plan-review-lifecycle.test.ts`.

use super::fakes::{Harness, eventually, text};
use super::tool_calls::{applied, ready};
use crate::inputs::Notice;
use nerve_contracts::{ConversationStatus, ToolCallState};
use serde_json::{Value, json};
use std::time::Duration;

const ACCEPTED: &str = "The user has accepted the plan. Please implement it.";

fn requests(h: &Harness) -> usize {
    h.fakes.requests.lock().unwrap().len()
}

/// A conversation whose model presented a plan, and the open review call.
async fn review(h: &Harness, sibling: bool) -> (String, String) {
    {
        let mut knobs = h.fakes.knobs();
        knobs.preview = ready("coding");
        knobs.apply_result = Ok(applied());
        knobs.plan = Ok("# Implementation plan\n\nA reviewed snapshot.".into());
    }
    let id = h.conversation().await;
    let mut blocks = vec![json!({
        "type": "toolCall", "id": "present_plan", "name": "plan_present",
        "arguments": { "file_path": "/plans/implementation.md" },
    })];
    if sibling {
        blocks.push(json!({
            "type": "toolCall", "id": "sibling_question", "name": "ask_user",
            "arguments": { "question": "Which option?" },
        }));
    }
    h.respond(super::fakes::response(blocks.into()));
    h.prompt(&id, "input_plan", "Present a plan").await;
    let snapshot = h
        .until(&id, |s| {
            s.tool_calls.len() == 1 + usize::from(sibling)
                && s.tool_calls
                    .iter()
                    .all(|call| call.state == ToolCallState::AwaitingInput)
        })
        .await;
    let call = snapshot
        .tool_calls
        .iter()
        .find(|call| call.tool_name == "plan_present")
        .unwrap();
    (id, call.id.clone())
}

async fn interaction(h: &Harness, call: &str) -> Value {
    serde_json::to_value(h.call(call).await.unwrap()).unwrap()["interaction"].clone()
}

async fn resolve(
    h: &Harness,
    call: &str,
    request: &str,
    resolution: Value,
) -> crate::Result<Value> {
    let params = serde_json::from_value(json!({
        "toolCallId": call,
        "resolutionRequestId": request,
        "resolution": resolution,
    }))
    .unwrap();
    let result = h.engine.resolve_interaction(params).await?;
    Ok(serde_json::to_value(result).unwrap())
}

/// An approval of the review as it is currently asked.
fn approve(request: &Value, transition: &str) -> Value {
    json!({ "kind": "plan_review", "decision": "approve", "confirmation": {
        "targetProfile": request["targetProfile"],
        "expectedRevision": request["expectedRevision"],
        "expectedDigest": request["expectedDigest"],
        "transitionId": transition,
        "choices": {
            "model": { "provider": "user", "modelId": "chosen-model" },
            "reasoningLevel": "high",
        },
    } })
}

async fn accepted_messages(h: &Harness, id: &str) -> Vec<String> {
    h.payloads(id, "user_message")
        .await
        .iter()
        .filter_map(|payload| payload["text"].as_str())
        .filter(|text| text.starts_with(ACCEPTED))
        .map(str::to_owned)
        .collect()
}

async fn responses_to(h: &Harness, id: &str, call: &str) -> Vec<Value> {
    let mut responses = h.payloads(id, "tool_call_response").await;
    responses.retain(|response| response["toolCallId"] == call);
    responses
}

async fn idle(h: &Harness, id: &str) {
    h.until(id, |s| {
        s.conversation.status == ConversationStatus::Idle && s.tool_calls.is_empty()
    })
    .await;
}

#[tokio::test]
async fn an_approved_plan_is_implemented_once_in_a_fresh_request() {
    for sibling in [false, true] {
        let mut h = Harness::new().await;
        let (id, call) = review(&h, sibling).await;
        let request = interaction(&h, &call).await["request"].clone();
        assert_eq!(request["targetProfile"]["name"], "coding");
        // Editing the tool's settings after presentation does not retarget the review.
        h.fakes.knobs().plan_profile = "planning".into();
        let mut resolution = approve(&request, "transition_plan");
        resolution["feedback"] = "Keep the reviewed scope.".into();
        let (first, duplicate) = tokio::join!(
            resolve(&h, &call, "resolution_plan", resolution.clone()),
            resolve(&h, &call, "resolution_plan", resolution.clone()),
        );
        assert_eq!(first.unwrap(), duplicate.unwrap());
        if sibling {
            let snapshot = h.engine.snapshot(&id).await.unwrap();
            assert_eq!(snapshot.conversation.status, ConversationStatus::Waiting);
            assert_eq!(requests(&h), 1);
            let question = snapshot
                .tool_calls
                .iter()
                .find(|call| call.tool_name == "ask_user")
                .unwrap();
            let answer = json!({ "kind": "user_input", "answers": { "answer": "Blue" } });
            h.resolve(&question.id, "resolution_sibling", answer)
                .await
                .unwrap();
        }
        eventually!(requests(&h) == 2);
        let messages = accepted_messages(&h, &id).await;
        assert_eq!(messages.len(), 1);
        let message = &messages[0];
        assert!(message.starts_with(&format!("{ACCEPTED}\n\nPlan file: ")));
        assert!(message.ends_with("/plan.md\n\nApproval feedback:\nKeep the reviewed scope."));
        assert!(!message.contains("A reviewed snapshot"));
        {
            let sent = h.fakes.requests.lock().unwrap();
            let messages = serde_json::to_value(&sent[1].messages).unwrap();
            assert!(messages.to_string().contains(ACCEPTED));
        }
        h.respond(text("Follow-up response"));
        idle(&h, &id).await;

        // A repeated acknowledgement neither applies again nor duplicates the result.
        h.fakes.knobs().apply_result = Err(crate::ports::PortError::new("must not reapply"));
        h.fakes.knobs().preview = Value::Null;
        let again = resolve(&h, &call, "resolution_plan", resolution)
            .await
            .unwrap();
        assert_eq!(again["status"], "resolved");
        let responses = responses_to(&h, &id, &call).await;
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0]["outcome"], "completed");
        let stored = &responses[0]["interactionResolution"];
        assert_eq!(stored["kind"], "plan_review");
        assert_eq!(stored["decision"], "approve");
        assert_eq!(stored["feedback"], "Keep the reviewed scope.");
        let applications = h.fakes.knobs().applied.clone();
        assert_eq!(applications.len(), 1);
        let choices = &applications[0].confirmation["choices"];
        assert_eq!(choices["model"]["modelId"], "chosen-model");
        assert_eq!(choices["reasoningLevel"], "high");
        assert_eq!(requests(&h), 2);
        assert!(!h.engine.snapshot(&id).await.unwrap().conversation.paused);
        assert_eq!(accepted_messages(&h, &id).await.len(), 1);
        h.restart().await;
        assert_eq!(accepted_messages(&h, &id).await.len(), 1);
    }
}

#[tokio::test]
async fn a_rejected_plan_pauses_until_the_user_writes_again() {
    // `(feedback, recover while pending, pending sibling)`.
    for (feedback, recover, sibling) in [
        (None, false, false),
        (Some("Use a smaller scope."), true, false),
        (None, true, true),
    ] {
        let mut h = Harness::new().await;
        let (id, call) = review(&h, sibling).await;
        if recover {
            h.restart().await;
        }
        h.prompt(
            &id,
            "input_already_queued",
            "A request queued before the rejection",
        )
        .await;
        let request = interaction(&h, &call).await["request"].clone();
        assert_eq!(request["targetProfile"]["name"], "coding");
        let mut resolution = json!({ "kind": "plan_review", "decision": "reject" });
        if let Some(feedback) = feedback {
            resolution["feedback"] = feedback.into();
        }
        let (first, duplicate) = tokio::join!(
            resolve(&h, &call, "resolution_plan", resolution.clone()),
            resolve(&h, &call, "resolution_plan", resolution.clone()),
        );
        assert_eq!(first.unwrap(), duplicate.unwrap());
        if sibling {
            let snapshot = h.engine.snapshot(&id).await.unwrap();
            assert_eq!(snapshot.conversation.status, ConversationStatus::Waiting);
            assert_eq!(requests(&h), 1);
            let question = snapshot.tool_calls[0].id.clone();
            let answer = json!({ "kind": "user_input", "answers": { "answer": "Blue" } });
            h.resolve(&question, "resolution_sibling", answer)
                .await
                .unwrap();
        }
        idle(&h, &id).await;
        resolve(&h, &call, "resolution_plan", resolution)
            .await
            .unwrap();
        let responses = responses_to(&h, &id, &call).await;
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0]["outcome"], "completed");
        let stored = &responses[0]["interactionResolution"];
        assert_eq!(stored["decision"], "reject");
        assert_eq!(stored["feedback"].as_str(), feedback);
        assert!(h.fakes.knobs().applied.is_empty());
        assert_eq!(requests(&h), 1);
        assert!(h.engine.snapshot(&id).await.unwrap().conversation.paused);

        // A notice does not lift the pause, nor does a restart.
        let content = serde_json::from_value(json!({
            "subtype": "task_result", "producer": "conv_child",
            "task": { "kind": "subagent", "id": "conv_child", "assignmentId": "a" },
            "outcome": "completed", "text": "Background work finished", "assetIds": [],
        }))
        .unwrap();
        h.engine
            .deliver_notice(Notice {
                conversation_id: id.clone(),
                input_id: "input_notice".into(),
                content,
                wake_when_idle: true,
            })
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(requests(&h), 1);
        h.restart().await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(requests(&h), 1);
        let snapshot = h.engine.snapshot(&id).await.unwrap();
        assert_eq!(snapshot.conversation.status, ConversationStatus::Idle);

        h.respond(text("Follow-up response"));
        h.prompt(
            &id,
            "input_followup",
            "Revise the plan with a smaller scope",
        )
        .await;
        eventually!(requests(&h) == 2);
        h.until(&id, |s| {
            s.conversation.status == ConversationStatus::Idle && !s.conversation.paused
        })
        .await;
        let users = h.events(&id).await;
        assert!(
            users
                .iter()
                .any(|event| event.input_id.as_deref() == Some("input_followup"))
        );
        assert!(h.fakes.knobs().applied.is_empty());
    }
}

async fn sql(h: &Harness, statement: &'static str) {
    h.engine
        .unit(move |unit| {
            unit.db.execute_batch(statement).unwrap();
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_failed_approval_keeps_the_review_open() {
    for failure in [
        "stale",
        "persistence",
        "queue",
        "settlement",
        "unrelated-edit",
    ] {
        let mut h = Harness::new().await;
        let (id, call) = review(&h, false).await;
        let mut request = interaction(&h, &call).await["request"].clone();
        match failure {
            "stale" => {
                h.fakes.knobs().apply_result = Ok(json!({
                    "status": "refresh_required",
                    "reason": "configuration_changed",
                    "diagnostics": [],
                }));
            }
            "persistence" | "unrelated-edit" => {
                h.fakes.knobs().apply_result =
                    Err(crate::ports::PortError::new("Injected persistence failure"));
            }
            "queue" => {
                sql(
                    &h,
                    "CREATE TRIGGER fail_queue BEFORE INSERT ON input_queue
                     BEGIN SELECT RAISE(ABORT, 'Injected queue failure'); END",
                )
                .await;
            }
            _ => {
                sql(
                    &h,
                    "CREATE TRIGGER fail_settlement BEFORE INSERT ON conversation_event
                     WHEN NEW.event_type = 'tool_call_response'
                     BEGIN SELECT RAISE(ABORT, 'Injected settlement failure'); END",
                )
                .await;
            }
        }
        let published = h.fakes.changes.lock().unwrap().len();
        let result = resolve(&h, &call, "failed", approve(&request, "failed")).await;
        match failure {
            "stale" => assert_eq!(result.unwrap()["status"], "refresh_required"),
            _ => assert!(result.is_err(), "{failure}"),
        }
        let pending = h.call(&call).await.unwrap();
        assert_eq!(pending.state, ToolCallState::AwaitingInput, "{failure}");
        let open = interaction(&h, &call).await;
        assert_eq!(open["kind"], "plan_review");
        assert!(open.get("resolution").is_none(), "{failure}: {open}");
        if failure != "unrelated-edit" {
            assert_eq!(open["request"], request);
        }
        assert!(h.engine.snapshot(&id).await.unwrap().queue.is_empty());
        for change in &h.fakes.changes.lock().unwrap()[published..] {
            if let crate::Change::EventAppended { event, .. } = change {
                assert_ne!(
                    event.kind,
                    nerve_contracts::ConversationEventType::ToolCallResponse
                );
            }
        }
        sql(
            &h,
            "DROP TRIGGER IF EXISTS fail_queue; DROP TRIGGER IF EXISTS fail_settlement;",
        )
        .await;
        assert!(responses_to(&h, &id, &call).await.is_empty());
        if failure != "stale" {
            // What a crash before the reopening would have left.
            h.patch_call(
                &call,
                json!({ "interaction": {
                    "kind": "plan_review",
                    "request": request,
                    "resolution": approve(&request, "failed"),
                    "resolutionRequestId": "failed",
                } }),
            )
            .await;
        }
        let applications = h.fakes.knobs().applied.len();
        if failure == "unrelated-edit" {
            // The choices are already active; an unrelated edit moved the revision.
            let mut preview = ready("coding");
            preview["preview"]["expectedRevision"] = 1.into();
            preview["preview"]["expectedDigest"] = "1".repeat(64).into();
            h.fakes.knobs().preview = preview;
            let retried = resolve(&h, &call, "failed", approve(&request, "failed"))
                .await
                .unwrap();
            assert_eq!(retried["status"], "refresh_required");
            let open = interaction(&h, &call).await;
            assert!(open.get("resolution").is_none());
            request = open["request"].clone();
            assert_eq!(request["expectedRevision"], 1);
        } else if failure != "stale" {
            h.fakes.knobs().plan = Ok("# Changed file must not replace the copy".into());
            h.restart().await;
            let open = interaction(&h, &call).await;
            assert!(open.get("resolution").is_none(), "{failure}: {open}");
            assert!(responses_to(&h, &id, &call).await.is_empty());
        }
        assert!(h.engine.snapshot(&id).await.unwrap().queue.is_empty());
        assert_eq!(h.fakes.knobs().applied.len(), applications, "{failure}");
        h.fakes.knobs().apply_result = Ok(applied());
        h.respond(text("Implemented once"));
        let fresh = resolve(&h, &call, "fresh", approve(&request, "fresh"))
            .await
            .unwrap();
        assert_eq!(fresh["status"], "applied", "{failure}");
        idle(&h, &id).await;
        assert_eq!(responses_to(&h, &id, &call).await.len(), 1);
    }
}
