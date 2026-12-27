//! `runtime/model-turn`, `prepared-request`, `request-freshness` and `retry-response`
//! tests. Prompt override resolution is the Configuration port's and image fitting the
//! Models port's, so of `model-turn` only the preview's passing through is checked here.

use super::fakes::{Harness, eventually, text, tool_call};
use crate::PreviewTarget;
use crate::ports::{ContextPatch, RetryPreferences};
use crate::turn::{TurnError, request_input};
use crate::{Change, Event};
use nerve_contracts::{ConversationStatus, LiveDelta};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

fn requests(h: &Harness) -> usize {
    h.fakes.requests.lock().unwrap().len()
}

/// `(system prompt, reasoning, messages)` of a sent request.
fn request(h: &Harness, index: usize) -> (String, Option<String>, Value) {
    let requests = h.fakes.requests.lock().unwrap();
    let request = &requests[index];
    (
        request.system_prompt.clone(),
        request.reasoning.clone(),
        serde_json::to_value(&request.messages).unwrap(),
    )
}

async fn status(h: &Harness, id: &str, wanted: ConversationStatus) {
    h.until(id, |s| s.conversation.status == wanted).await;
}

async fn count(h: &Harness, id: &str, find: impl Fn(&Event) -> bool) -> usize {
    h.events(id)
        .await
        .iter()
        .filter(|event| find(event))
        .count()
}

async fn append_history(h: &Harness, id: &str, repeats: usize) {
    let id = id.to_owned();
    h.engine
        .unit(move |unit| {
            for index in 0..10 {
                unit.append_event(
                    &id,
                    nerve_contracts::ConversationEventType::UserMessage,
                    nerve_contracts::LlmRepresentation::User,
                    None,
                    None,
                    json!({
                        "text": format!("Message {index}: {}", "history ".repeat(repeats)),
                        "originalText": "History", "acceptedAt": unit.engine.now(),
                        "source": "user", "senderConversationId": null,
                    }),
                )?;
            }
            Ok(())
        })
        .await
        .unwrap();
}

fn checkpoint() -> Value {
    let summary: String = crate::compaction::summary::REQUIRED_HEADINGS
        .iter()
        .map(|heading| format!("## {heading}\nx\n"))
        .collect();
    text(&summary)
}

fn failure(message: &str, overflow: bool) -> Value {
    let mut failure = super::fakes::response(json!([]));
    failure["stopReason"] = "error".into();
    failure["errorMessage"] = message.into();
    failure["overflow"] = overflow.into();
    failure
}

fn retries(max_retries: u32) -> RetryPreferences {
    RetryPreferences {
        enabled: true,
        max_retries,
        base_delay_ms: 1,
    }
}

#[tokio::test]
async fn a_preview_of_a_conversation_that_does_not_exist_creates_none() {
    let h = Harness::new().await;
    let target = PreviewTarget::New {
        project_id: h.project_id.clone(),
        context: ContextPatch {
            instructions: Some(Some("Draft instructions".into())),
            ..ContextPatch::default()
        },
        working_directory: None,
        overrides: Some(
            serde_json::from_value(json!({
                "model": { "provider": "chosen", "modelId": "chosen" },
                "reasoningLevel": "high",
            }))
            .unwrap(),
        ),
        agent_profile: None,
    };
    h.engine.preview_system_prompt(target).await.unwrap();
    let previews = h.fakes.knobs().prompt_previews.clone();
    assert_eq!(previews.len(), 1);
    assert_eq!(previews[0].conversation.id, None);
    assert_eq!(previews[0].project_dir, "/work");
    assert_eq!(
        previews[0].context.instructions,
        Some(Some("Draft instructions".into()))
    );
    let overrides = serde_json::to_value(&previews[0].overrides).unwrap();
    assert_eq!(overrides["model"]["modelId"], "chosen");
    assert_eq!(h.fakes.knobs().resolutions, 0);
    let listed = h
        .db(|db| crate::store::conversations::identities(db).unwrap())
        .await;
    assert!(listed.is_empty());
}

#[tokio::test]
async fn a_saved_preview_runs_no_model_and_changes_nothing() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let before = h.engine.snapshot(&id).await.unwrap().last_sequence;
    let target = PreviewTarget::Saved(id.clone());
    h.engine.preview_system_prompt(target).await.unwrap();
    assert_eq!(h.fakes.knobs().resolutions, 0);
    let after = h.engine.snapshot(&id).await.unwrap().last_sequence;
    assert_eq!(before, after);
}

#[tokio::test]
async fn preparation_captures_again_when_the_configuration_changed_during_resolution() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let key = id.clone();
    let (conversation, context) = h
        .db(move |db| {
            (
                crate::store::conversations::get(db, &key).unwrap().unwrap(),
                crate::store::conversations::context(db, &key)
                    .unwrap()
                    .unwrap(),
            )
        })
        .await;
    let config = h
        .engine
        .ports()
        .configuration
        .resolve_config(context)
        .await
        .unwrap();
    let input = request_input(&conversation, config, "/work".into(), Vec::new());
    let cancel = CancellationToken::new();
    h.fakes.knobs().stale_resolves = 1;
    let prepared = h
        .engine
        .prepare_request(input, &cancel)
        .await
        .unwrap_or_else(|_| panic!("not prepared"));
    assert_eq!(h.fakes.knobs().captures, 2);
    assert_eq!(h.fakes.knobs().resolutions, 2);
    assert_eq!(prepared.capture_id, "capture2");
    assert_eq!(h.fakes.knobs().released, ["capture1"]);
    h.fakes.knobs().generation += 1;
    let result = h
        .engine
        .run_prepared(
            &id,
            "turn",
            &[],
            Default::default(),
            serde_json::from_value(json!("off")).unwrap(),
            &prepared,
            &Default::default(),
        )
        .await;
    assert!(matches!(result, Err(TurnError::Stale)));
    assert_eq!(requests(&h), 0);
}

#[tokio::test]
async fn a_retry_prepares_anew_without_replaying_the_input() {
    let h = Harness::new().await;
    {
        let mut knobs = h.fakes.knobs();
        knobs.retry = retries(1);
        knobs.system_prompt = Some("old");
    }
    let id = h.conversation().await;
    h.prompt(&id, "input_once", "Go").await;
    eventually!(requests(&h) == 1);
    {
        let mut knobs = h.fakes.knobs();
        knobs.system_prompt = Some("new");
        knobs.reasoning = Some("high");
        knobs.generation += 1;
    }
    h.respond(failure("transient failure", false));
    eventually!(requests(&h) == 2);
    let (first, second) = (request(&h, 0), request(&h, 1));
    assert_eq!((first.0.as_str(), first.1), ("old", None));
    assert_eq!(
        (second.0.as_str(), second.1.as_deref()),
        ("new", Some("high"))
    );
    assert_eq!(first.2, second.2);
    // A queued input continues the execution after the reply, with its own preparation.
    {
        let mut knobs = h.fakes.knobs();
        knobs.system_prompt = Some("continuation");
        knobs.reasoning = None;
        knobs.generation += 1;
    }
    h.prompt(&id, "input_next", "Continue").await;
    h.respond(text("Done"));
    eventually!(requests(&h) == 3);
    let third = request(&h, 2);
    assert_eq!((third.0.as_str(), third.1), ("continuation", None));
    h.respond(text("Continued"));
    status(&h, &id, ConversationStatus::Idle).await;
    assert_eq!(h.fakes.knobs().captures, 3);
    let once = |event: &Event| event.input_id.as_deref() == Some("input_once");
    assert_eq!(count(&h, &id, once).await, 1);
    let started = |event: &Event| matches!(event.execution_state(), Some(("started", _)));
    assert_eq!(count(&h, &id, started).await, 1);
}

#[tokio::test]
async fn a_compaction_before_the_next_request_lets_a_later_save_win() {
    // `overflow` and `capacity` of the reference: the provider rejects the size, or a
    // smaller model was saved while the failed request ran.
    for overflow in [true, false] {
        let h = Harness::new().await;
        {
            let mut knobs = h.fakes.knobs();
            knobs.retry = retries(1);
            knobs.system_prompt = Some("old");
            knobs.context_window = if overflow { 100_000 } else { 1_000_000 };
        }
        let id = h.conversation().await;
        append_history(&h, &id, if overflow { 1_000 } else { 6_000 }).await;
        h.prompt(&id, "input_once", "Go").await;
        eventually!(requests(&h) == 1);
        {
            let mut knobs = h.fakes.knobs();
            knobs.system_prompt = Some("new");
            knobs.context_window = 100_000;
            knobs.generation += 1;
        }
        h.respond(if overflow {
            failure("maximum context length exceeded", true)
        } else {
            failure("transient failure", false)
        });
        // The summary request.
        eventually!(requests(&h) == 2);
        {
            let mut knobs = h.fakes.knobs();
            knobs.system_prompt = Some("after compaction");
            knobs.reasoning = Some("low");
            knobs.generation += 1;
        }
        h.respond(checkpoint());
        eventually!(requests(&h) == 3);
        let next = request(&h, 2);
        assert_eq!(
            (next.0.as_str(), next.1.as_deref()),
            ("after compaction", Some("low"))
        );
        h.respond(text("Done"));
        status(&h, &id, ConversationStatus::Idle).await;
        let once = |event: &Event| event.input_id.as_deref() == Some("input_once");
        assert_eq!(count(&h, &id, once).await, 1);
    }
}

#[tokio::test]
async fn compaction_captures_its_own_settings_and_no_request() {
    let h = Harness::new().await;
    h.fakes.knobs().reasoning = Some("high");
    let id = h.conversation().await;
    append_history(&h, &id, 1_000).await;
    h.engine.compact(&id).await.unwrap();
    eventually!(requests(&h) == 1);
    assert_eq!(request(&h, 0).1.as_deref(), Some("high"));
    h.fakes.knobs().reasoning = None;
    h.respond(checkpoint());
    let compaction =
        |event: &Event| event.kind == nerve_contracts::ConversationEventType::Compaction;
    eventually!(count(&h, &id, compaction).await == 1);
    assert_eq!(h.fakes.knobs().captures, 0);
    assert_eq!(h.fakes.knobs().compaction_captures, 1);
}

#[tokio::test]
async fn retry_preferences_are_captured_once_per_sequence() {
    let h = Harness::new().await;
    h.fakes.knobs().retry = retries(1);
    let id = h.conversation().await;
    h.respond(failure("transient failure", false));
    h.prompt(&id, "input", "Go").await;
    let retrying = |event: &Event| matches!(event.execution_state(), Some(("retrying", _)));
    eventually!(count(&h, &id, retrying).await == 1);
    h.fakes.knobs().retry.enabled = false;
    eventually!(requests(&h) == 2);
    h.respond(failure("transient failure", false));
    status(&h, &id, ConversationStatus::Failed).await;
    assert_eq!(h.fakes.knobs().retry_captures, 1);
    assert_eq!(count(&h, &id, retrying).await, 1);
    assert_eq!(requests(&h), 2);
}

#[tokio::test]
async fn a_manual_retry_repeats_the_prepared_request_and_fences_the_hung_one() {
    for stop in [false, true] {
        let h = Harness::new().await;
        h.fakes.knobs().hang_next = true;
        h.fakes.knobs().hold = true;
        let id = h.conversation().await;
        h.engine.retry_response(&id);
        h.prompt(&id, "input", "Do it").await;
        eventually!(h.fakes.hung.lock().unwrap().is_some());
        {
            let mut knobs = h.fakes.knobs();
            knobs.system_prompt = Some("New prompt");
            knobs.reasoning = Some("high");
            knobs.generation += 1;
        }
        if !stop {
            h.respond(tool_call("call", "echo", json!({ "text": "once" })));
        }
        h.engine.retry_response(&id);
        h.engine.retry_response(&id);
        let (mut sink, signal) = h.fakes.hung.lock().unwrap().take().unwrap();
        let mut late = move || {
            sink(crate::ports::StreamEvent::TextDelta {
                content_index: 0,
                delta: "late".into(),
            });
        };
        if stop {
            h.engine.stop(&id).await.unwrap();
            late();
            tokio::time::sleep(Duration::from_millis(20)).await;
            // Stop is a database job here, so the retry may get to send before it lands.
            assert!(requests(&h) <= 2);
            assert_eq!(h.fakes.dispatches(), 0);
        } else {
            eventually!(h.fakes.dispatches() == 1);
            eventually!(signal.is_cancelled());
            assert_eq!(requests(&h), 2);
            assert_eq!(h.fakes.knobs().captures, 1);
            assert_eq!(h.fakes.knobs().resolutions, 1);
            assert_eq!(request(&h, 0), request(&h, 1));
            h.engine.retry_response(&id);
            late();
            h.respond(text("Done"));
            h.fakes.finish_executions();
            status(&h, &id, ConversationStatus::Idle).await;
            assert_eq!(h.fakes.dispatches(), 1);
            assert_eq!(requests(&h), 3);
        }
        let changes = h.fakes.changes.lock().unwrap();
        let mut resets = 0;
        let mut users = 0;
        for change in changes.iter() {
            match change {
                Change::Live { delta, .. } => match delta {
                    LiveDelta::AssistantReset { .. } => resets += 1,
                    LiveDelta::AssistantText { delta, .. } => assert_ne!(delta, "late"),
                    _ => {}
                },
                Change::EventAppended { event, .. }
                    if event.kind == nerve_contracts::ConversationEventType::UserMessage =>
                {
                    users += 1;
                }
                _ => {}
            }
        }
        assert_eq!(users, 1);
        if !stop {
            assert_eq!(resets, 1);
        }
    }
}
