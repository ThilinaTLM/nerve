//! `tool-calls/tool-call.service.test.ts`, `core-tool-handlers.test.ts`,
//! `tool-call-arguments.test.ts` and the settlement parts of `tool-result.service.test.ts`.

use super::fakes::{Harness, eventually, response, text, tool_call};
use crate::ports::PortError;
use nerve_contracts::{ConversationStatus, ToolCallState};
use serde_json::{Value, json};
use std::time::Duration;

/// Submits a prompt whose first answer is one call.
async fn call(harness: &Harness, tool: &str, arguments: Value) -> String {
    let id = harness.conversation().await;
    harness.respond(tool_call("provider", tool, arguments));
    harness.respond(text("done"));
    harness.prompt(&id, "input", "go").await;
    id
}

async fn first_response(harness: &Harness, id: &str) -> Value {
    eventually!(!harness.payloads(id, "tool_call_response").await.is_empty());
    harness.payloads(id, "tool_call_response").await[0].clone()
}

/// The stored complete result of the call of a response.
fn stored(harness: &Harness, id: &str, response: &Value) -> Value {
    let call = response["toolCallId"].as_str().unwrap();
    let path = harness
        .data_dir
        .join(format!("conversations/{id}/tool-calls/{call}/result.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[tokio::test]
async fn a_failed_host_call_keeps_structured_details() {
    let h = Harness::new().await;
    let details = json!({ "appliedCount": 0, "operations": [{ "status": "failed" }] });
    h.fakes.knobs().tools = vec!["edit"];
    h.fakes.knobs().tool_error = Some(PortError {
        message: "edit failed: no match".into(),
        details: Some(details.clone()),
        cancelled: false,
    });
    let id = call(&h, "edit", json!({ "path": "a" })).await;
    let response = first_response(&h, &id).await;
    assert_eq!(response["outcome"], "failed");
    let preview = &response["userProjection"]["resultPreview"];
    assert_eq!(preview["content"], "edit failed: no match");
    assert_eq!(preview["details"], details);
    assert_eq!(stored(&h, &id, &response)["details"], details);
}

#[tokio::test]
async fn a_failed_delegation_keeps_its_rejected_assignments() {
    let h = Harness::new().await;
    h.fakes.knobs().profiles = vec!["developer".into()];
    h.fakes.knobs().resolve_error = Some("Unknown profile \"missing\"".into());
    let assignments = json!([{ "name": "worker", "profile": "missing", "prompt": "Help" }]);
    let id = call(&h, "subagent_prompt", json!({ "assignments": assignments })).await;
    let response = first_response(&h, &id).await;
    assert_eq!(response["outcome"], "failed", "{response}");
    let found = &response["userProjection"]["resultPreview"]["details"]["assignments"];
    assert_eq!(found[0]["name"], "worker");
    assert_eq!(found[0]["profile"], "missing");
    assert_eq!(found[0]["disposition"], "rejected");
    assert!(
        found[0]["reason"]
            .as_str()
            .unwrap()
            .contains("Unknown profile")
    );
    assert_eq!(stored(&h, &id, &response)["details"]["assignments"], *found);
}

#[tokio::test]
async fn a_call_to_a_tool_the_request_did_not_offer_fails_without_executing() {
    let h = Harness::new().await;
    let id = call(&h, "web_fetch", json!({ "url": "https://example.com" })).await;
    let response = first_response(&h, &id).await;
    assert_eq!(response["outcome"], "failed");
    assert!(
        response["agentProjection"]
            .to_string()
            .contains("web_fetch: not available in this conversation")
    );
    assert_eq!(h.fakes.dispatches(), 0);
}

#[tokio::test]
async fn a_refused_tool_stays_refused_after_a_crash() {
    let mut h = Harness::new().await;
    // The failure never reaches disk: the crash window.
    h.fakes.knobs().projection_error = Some("disk".into());
    let id = call(&h, "web_fetch", json!({ "url": "https://example.com" })).await;
    eventually!(h.engine.snapshot(&id).await.unwrap().tool_calls.len() == 1);
    h.shutdown().await;
    h.fakes.knobs().projection_error = None;
    h.restart().await;
    let response = first_response(&h, &id).await;
    assert_eq!(h.fakes.dispatches(), 0);
    assert_eq!(response["outcome"], "failed");
    assert_eq!(response["supervision"], Value::Null);
    assert!(
        response["agentProjection"]
            .to_string()
            .contains("web_fetch: not available in this conversation")
    );
}

#[tokio::test]
async fn unparsable_provider_arguments_fail_with_the_message_and_byte_count() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let raw = r#"{"path": "a.ts", "edits": ["#;
    h.respond(response(json!([{
        "type": "toolCall",
        "id": "provider",
        "name": "echo",
        "arguments": {},
        "argumentsError": format!("Unexpected end of JSON input\n\nReceived arguments:\n{raw}"),
    }])));
    h.respond(text("done"));
    h.prompt(&id, "input", "go").await;
    let response = first_response(&h, &id).await;
    assert_eq!(response["outcome"], "failed");
    let expected = format!(
        "The tool arguments could not be parsed ({} bytes received): Unexpected end of JSON input",
        raw.len()
    );
    let reason = response["agentProjection"][0]["text"].as_str().unwrap();
    assert!(reason.contains(&expected), "{reason}");
    assert!(h.fakes.knobs().prepared.is_empty());
    // The raw text stays in the stored assistant event.
    let stored = h.payloads(&id, "assistant_message").await[0].to_string();
    assert!(stored.contains("Received arguments"));
}

#[tokio::test]
async fn schema_invalid_arguments_fail_before_admission() {
    let h = Harness::new().await;
    h.fakes.knobs().invalid_arguments = Some("echo: missing required \"path\"".into());
    let id = call(&h, "echo", json!({})).await;
    let response = first_response(&h, &id).await;
    assert_eq!(response["outcome"], "failed");
    assert!(
        response["agentProjection"]
            .to_string()
            .contains("missing required")
    );
    assert!(h.fakes.knobs().prepared.is_empty());
}

#[tokio::test]
async fn the_producers_reduction_is_recorded_when_this_pass_reduces_nothing() {
    let h = Harness::new().await;
    let producer = json!({
        "version": 1, "profile": "script_output", "strategy": "head_tail",
        "terminalOutcomePrecedence": false, "fastPath": false, "recovery": "none",
        "artifactRoles": [], "counts": [], "originalTextBytes": 100,
        "displayedTextBytes": 10, "originalTextLines": 10, "displayedTextLines": 1,
    });
    h.fakes.knobs().tool_error = Some(PortError {
        message: "out".into(),
        details: Some(json!({ "agentProjectionSnapshot": producer })),
        cancelled: false,
    });
    let id = call(&h, "echo", json!({})).await;
    let response = first_response(&h, &id).await;
    assert_eq!(response["agentProjectionSnapshot"], producer);

    eventually!(h.history(&id).await.iter().any(|name| name == "completed"));
    h.fakes.knobs().fast_path = false;
    h.respond(tool_call("again", "echo", json!({})));
    h.respond(text("done"));
    h.prompt(&id, "second", "again").await;
    eventually!(h.payloads(&id, "tool_call_response").await.len() == 2);
    let response = h.payloads(&id, "tool_call_response").await[1].clone();
    assert_eq!(
        response["agentProjectionSnapshot"]["profile"],
        "source_text"
    );
}

// ask_user

async fn asked(harness: &Harness, arguments: Value) -> (String, Value) {
    let id = call(harness, "ask_user", arguments).await;
    let snapshot = harness
        .until(&id, |s| {
            s.tool_calls
                .first()
                .is_some_and(|call| call.state == ToolCallState::AwaitingInput)
        })
        .await;
    (id, serde_json::to_value(&snapshot.tool_calls[0]).unwrap())
}

/// The canonical result of an answer.
async fn answered(arguments: Value, resolution: Value) -> Value {
    let h = Harness::new().await;
    let (id, call) = asked(&h, arguments).await;
    h.resolve(call["id"].as_str().unwrap(), "request", resolution)
        .await
        .unwrap();
    let response = first_response(&h, &id).await;
    serde_json::from_str(response["agentProjection"][0]["text"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn an_answer_resolves_to_the_canonical_card_result() {
    let result = answered(
        json!({ "question": "Which?" }),
        json!({ "kind": "user_input", "answers": { "answer": "Blue" } }),
    )
    .await;
    assert_eq!(
        result,
        json!({ "questions": [
            { "id": "answer", "question": "Which?", "answer": { "text": "Blue" } },
        ] })
    );
}

#[tokio::test]
async fn a_dismissal_resolves_with_an_explicit_flag() {
    let result = answered(
        json!({ "question": "Which?" }),
        json!({ "kind": "user_input", "answers": {}, "dismissed": true }),
    )
    .await;
    assert_eq!(
        result,
        json!({
            "questions": [{ "id": "answer", "question": "Which?", "skipped": true }],
            "dismissed": true,
        })
    );
}

/// Dismisses the open question and ends the run.
async fn dismiss_and_stop(h: &Harness, call: &Value) {
    let resolution =
        json!({ "kind": "user_input", "answers": {}, "dismissed": true, "stop": true });
    h.resolve(call["id"].as_str().unwrap(), "request", resolution)
        .await
        .unwrap();
}

async fn sent(h: &Harness) -> usize {
    // Time for a request that must not come.
    tokio::time::sleep(Duration::from_millis(20)).await;
    h.fakes.requests.lock().unwrap().len()
}

#[tokio::test]
async fn a_dismissal_with_stop_ends_the_run_until_the_user_writes_again() {
    for restart in [false, true] {
        let mut h = Harness::new().await;
        let (id, call) = asked(&h, json!({ "question": "Which?" })).await;
        if restart {
            h.restart().await;
        }
        dismiss_and_stop(&h, &call).await;
        let snapshot = h
            .until(&id, |s| {
                s.conversation.status == ConversationStatus::Idle && s.tool_calls.is_empty()
            })
            .await;
        assert!(snapshot.conversation.paused);
        assert_eq!(sent(&h).await, 1);

        h.respond(text("Something else"));
        h.prompt(&id, "input_next", "Do something else").await;
        h.until(&id, |s| {
            s.conversation.status == ConversationStatus::Idle && !s.conversation.paused
        })
        .await;
        assert_eq!(sent(&h).await, 2);
    }
}

#[tokio::test]
async fn a_dismissal_with_stop_starts_the_prompt_that_was_already_queued() {
    for restart in [false, true] {
        let mut h = Harness::new().await;
        let (id, call) = asked(&h, json!({ "question": "Which?" })).await;
        if restart {
            h.restart().await;
        }
        h.prompt(&id, "input_queued", "Do something else").await;
        h.respond(text("Something else"));
        dismiss_and_stop(&h, &call).await;
        let snapshot = h
            .until(&id, |s| {
                s.conversation.status == ConversationStatus::Idle && s.queue.is_empty()
            })
            .await;
        assert!(!snapshot.conversation.paused);
        assert_eq!(sent(&h).await, 2);
        // The dismissed run ended; the prompt has a run of its own.
        let started = h.payloads(&id, "system_event").await;
        let started = started
            .iter()
            .filter(|event| event["transition"] == "started");
        assert_eq!(started.count(), 2);
    }
}

#[tokio::test]
async fn several_questions_are_stored_with_ids() {
    let h = Harness::new().await;
    let (_, call) = asked(
        &h,
        json!({ "questions": [{ "question": "One?" }, { "question": "Two?" }] }),
    )
    .await;
    assert_eq!(
        call["interaction"],
        json!({ "kind": "user_input", "request": { "questions": [
            { "id": "q1", "question": "One?" },
            { "id": "q2", "question": "Two?" },
        ] } })
    );
}

#[tokio::test]
async fn answers_are_trimmed_and_missing_ones_skipped() {
    let questions = json!({ "questions": [
        { "id": "one", "question": "One?" },
        { "id": "two", "question": "Two?" },
        { "id": "three", "question": "Three?" },
        { "id": "four", "question": "Four?" },
    ] });
    let all = answered(
        questions.clone(),
        json!({ "kind": "user_input", "answers": {
            "one": " A ",
            "two": [" B ", "C"],
            "three": { "option": " Yes ", "text": " because " },
            "four": "Done",
        } }),
    )
    .await;
    assert_eq!(
        all["questions"],
        json!([
            { "id": "one", "question": "One?", "answer": { "text": "A" } },
            { "id": "two", "question": "Two?", "answer": { "text": "B, C" } },
            { "id": "three", "question": "Three?",
              "answer": { "option": "Yes", "text": "because" } },
            { "id": "four", "question": "Four?", "answer": { "text": "Done" } },
        ])
    );
    let some = answered(
        questions,
        json!({ "kind": "user_input", "answers": {
            "one": "A", "three": { "option": " ", "text": " " }, "four": [],
        } }),
    )
    .await;
    assert_eq!(
        some["questions"],
        json!([
            { "id": "one", "question": "One?", "answer": { "text": "A" } },
            { "id": "two", "question": "Two?", "skipped": true },
            { "id": "three", "question": "Three?", "skipped": true },
            { "id": "four", "question": "Four?", "skipped": true },
        ])
    );
}

// plan_present

pub(super) fn ready(name: &str) -> Value {
    json!({ "status": "ready", "preview": {
        "targetDefinition": {
            "schemaVersion": 1, "name": name, "whenToUse": "Implementing",
            "usableBy": "both", "instructions": "Implement the plan.",
        },
        "changedFields": [],
        "unchangedRequirements": [],
        "targetProfile": { "name": name, "digest": "0".repeat(64) },
        "source": "user",
        "expectedRevision": 0,
        "expectedDigest": "missing",
        "recommendations": {},
        "requirements": {},
        "resolution": { "settings": {}, "provenance": {}, "diagnostics": [] },
    } })
}

pub(super) fn applied() -> Value {
    json!({
        "status": "applied",
        "source": {
            "revision": 1,
            "digest": "missing",
            "scope": { "scope": "conversation", "conversationId": "c" },
            "path": "config/agent.json",
            "generation": 1,
        },
        "effective": { "status": "unavailable", "conversationId": "c", "diagnostics": [{
            "scope": "user", "document": "agent", "path": "/a", "code": "x",
            "pointer": "", "affectedCapability": "x", "recoveryChoices": ["reload"],
        }] },
    })
}

pub(super) fn approval() -> Value {
    json!({ "kind": "plan_review", "decision": "approve", "confirmation": {
        "targetProfile": { "name": "implementation", "digest": "0".repeat(64) },
        "expectedRevision": 0,
        "expectedDigest": "missing",
        "transitionId": "approve-plan",
        "choices": {
            "model": { "provider": "openai", "modelId": "approved" },
            "reasoningLevel": "high",
        },
    } })
}

pub(super) async fn presented(harness: &Harness) -> (String, Value) {
    {
        let mut knobs = harness.fakes.knobs();
        knobs.preview = ready("implementation");
        knobs.apply_result = Ok(applied());
        knobs.plan_profile = "implementation".into();
    }
    let id = call(
        harness,
        "plan_present",
        json!({ "file_path": "/plans/p.md" }),
    )
    .await;
    let snapshot = harness
        .until(&id, |s| {
            s.tool_calls
                .first()
                .is_some_and(|call| call.state == ToolCallState::AwaitingInput)
        })
        .await;
    (id, serde_json::to_value(&snapshot.tool_calls[0]).unwrap())
}

#[tokio::test]
async fn presenting_a_plan_requests_review_without_changing_the_profile() {
    let h = Harness::new().await;
    let (_, call) = presented(&h).await;
    assert_eq!(call["interaction"]["kind"], "plan_review");
    assert_eq!(
        call["interaction"]["request"]["targetProfile"]["name"],
        "implementation"
    );
    assert!(h.fakes.knobs().applied.is_empty());
}

#[tokio::test]
async fn approval_switches_to_the_captured_profile_with_the_approved_choices() {
    let h = Harness::new().await;
    let (id, call) = presented(&h).await;
    h.resolve(call["id"].as_str().unwrap(), "approve", approval())
        .await
        .unwrap();
    let response = first_response(&h, &id).await;
    assert!(
        response["agentProjection"]
            .to_string()
            .contains("Plan approved")
    );
    let applied = h.fakes.knobs().applied.clone();
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].conversation_id, id);
    let confirmation = &applied[0].confirmation;
    assert_eq!(confirmation["targetProfile"]["name"], "implementation");
    assert_eq!(
        confirmation["choices"],
        approval()["confirmation"]["choices"]
    );
}

#[tokio::test]
async fn rejection_leaves_the_profile_returns_feedback_and_ends_the_run() {
    let h = Harness::new().await;
    let (id, call) = presented(&h).await;
    h.resolve(
        call["id"].as_str().unwrap(),
        "reject",
        json!({ "kind": "plan_review", "decision": "reject", "feedback": "Use a smaller scope." }),
    )
    .await
    .unwrap();
    let response = first_response(&h, &id).await;
    assert_eq!(
        response["agentProjection"][0]["text"],
        "Plan rejected. Use a smaller scope."
    );
    assert!(h.fakes.knobs().applied.is_empty());
    eventually!(
        h.history(&id)
            .await
            .last()
            .is_some_and(|e| e == "completed")
    );
    assert_eq!(h.fakes.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn plan_review_asks_for_the_profile_of_its_request() {
    let mut h = Harness::new().await;
    let (_, call) = presented(&h).await;
    let call = call["id"].as_str().unwrap().to_owned();
    assert_eq!(h.fakes.knobs().plan_captures, [Some("capture1".to_owned())]);
    // A recovered call has no process-local capture, so the current settings count.
    h.patch_call(&call, json!({ "state": "ready", "interaction": null }))
        .await;
    h.fakes.knobs().plan_profile = "changed".into();
    h.fakes.knobs().preview = ready("changed");
    h.restart().await;
    eventually!(h.call(&call).await.is_some_and(|c| c.interaction.is_some()));
    assert_eq!(h.fakes.knobs().plan_captures[1], None);
    let row = serde_json::to_value(h.call(&call).await).unwrap();
    assert_eq!(
        row["interaction"]["request"]["targetProfile"]["name"],
        "changed"
    );
}

#[tokio::test]
async fn an_interrupted_approval_refreshes_or_stays_unavailable_without_applying() {
    let h = Harness::new().await;
    let (_, call) = presented(&h).await;
    let id = call["id"].as_str().unwrap().to_owned();
    let mut interaction = call["interaction"].clone();
    interaction["resolution"] = approval();
    interaction["resolutionRequestId"] = "accepted".into();
    h.patch_call(&id, json!({ "interaction": interaction }))
        .await;
    h.engine.reconcile_plan_reviews(None).await.unwrap();
    let row = serde_json::to_value(h.call(&id).await).unwrap();
    assert!(row["interaction"]["resolution"].is_null(), "{row}");
    assert_eq!(row["interaction"]["kind"], "plan_review");

    h.patch_call(&id, json!({ "interaction": interaction }))
        .await;
    h.fakes.knobs().preview = json!({ "status": "unavailable", "diagnostics": [{
        "scope": "conversation", "scopeId": "c", "document": "agent", "path": "/agent.json",
        "code": "unavailable", "pointer": "", "affectedCapability": "plan-review",
        "recoveryChoices": ["reload"],
    }] });
    h.engine.reconcile_plan_reviews(None).await.unwrap();
    assert!(h.call(&id).await.is_some());
    assert!(h.fakes.knobs().applied.is_empty());
}

#[tokio::test]
async fn approval_without_a_captured_copy_fails_before_saving_configuration() {
    let h = Harness::new().await;
    let (_, call) = presented(&h).await;
    let id = call["id"].as_str().unwrap().to_owned();
    let mut interaction = call["interaction"].clone();
    interaction["request"]
        .as_object_mut()
        .unwrap()
        .remove("content");
    h.patch_call(&id, json!({ "interaction": interaction }))
        .await;
    let error = h.resolve(&id, "accepted", approval()).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Captured plan content is unavailable"),
        "{error}"
    );
    assert!(h.fakes.knobs().applied.is_empty());
}
