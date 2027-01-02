//! `runtime/compaction-lifecycle.test.ts`. A model request stays open until the test
//! answers it, so the number of requests tells which one is in flight.

use super::fakes::{Harness, eventually, response, text, tool_call};
use crate::change::Change;
use crate::compaction::summary::REQUIRED_HEADINGS;
use crate::inputs::Notice;
use nerve_contracts::{
    CompactionOperation, CompactionOperationReason as Reason, CompactionOperationStatus as Status,
    ConversationEventType as Kind, ConversationStatus, LlmRepresentation,
};
use serde_json::{Value, json};

fn checkpoint() -> String {
    REQUIRED_HEADINGS
        .iter()
        .map(|heading| format!("## {heading}\nx\n"))
        .collect()
}

struct Fixture {
    h: Harness,
    id: String,
    /// The newest event of the history.
    head: String,
}

/// Appends ten prompts of `repeats` words each; returns the last event's id.
async fn history(h: &Harness, id: &str, repeats: usize) -> String {
    let id = id.to_owned();
    h.engine
        .unit(move |unit| {
            let mut head = String::new();
            for index in 0..10 {
                let text = format!("Message {index}: {}", "history ".repeat(repeats));
                let event = unit.append_event(
                    &id,
                    Kind::UserMessage,
                    LlmRepresentation::User,
                    None,
                    None,
                    json!({
                        "text": text, "originalText": "History",
                        "acceptedAt": unit.engine.now(), "source": "user",
                        "senderConversationId": null,
                    }),
                )?;
                head = event.id;
            }
            Ok(head)
        })
        .await
        .unwrap()
}

async fn fixture(repeats: usize) -> Fixture {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let head = history(&h, &id, repeats).await;
    Fixture { h, id, head }
}

impl Fixture {
    fn operation(&self) -> Option<CompactionOperation> {
        self.h.engine.compaction(&self.id)
    }

    fn status(&self) -> Option<Status> {
        self.operation().map(|operation| operation.status)
    }

    fn requests(&self) -> usize {
        self.h.fakes.requests.lock().unwrap().len()
    }

    async fn requested(&self, count: usize) {
        eventually!(self.requests() >= count);
    }

    async fn compact(&self) {
        self.h.engine.compact(&self.id).await.unwrap();
    }

    async fn idle(&self) {
        self.h
            .until(&self.id, |s| {
                s.conversation.status == ConversationStatus::Idle
                    && s.compaction
                        .as_ref()
                        .and_then(Option::as_ref)
                        .is_none_or(|operation| {
                            !matches!(operation.status, Status::Queued | Status::Running)
                        })
            })
            .await;
    }

    async fn position(&self, find: impl Fn(&crate::Event) -> bool) -> Option<usize> {
        self.h.events(&self.id).await.iter().position(find)
    }

    async fn compactions(&self) -> usize {
        self.h.payloads(&self.id, "compaction").await.len()
    }

    /// The execution transitions in the history.
    async fn transitions(&self) -> Vec<String> {
        self.h
            .events(&self.id)
            .await
            .iter()
            .filter_map(|event| event.execution_state().map(|(name, _)| name.to_owned()))
            .collect()
    }

    /// The statuses in the conversation summaries published since `from`.
    fn published_statuses(&self, from: usize) -> Vec<ConversationStatus> {
        self.h.fakes.changes.lock().unwrap()[from..]
            .iter()
            .filter_map(|change| match change {
                Change::ConversationChanged { summary } if summary.id == self.id => {
                    Some(summary.status)
                }
                _ => None,
            })
            .collect()
    }

    fn published(&self) -> usize {
        self.h.fakes.changes.lock().unwrap().len()
    }
}

fn notice(conversation: &str, input_id: &str, wake: bool) -> Notice {
    let content = serde_json::from_value(json!({
        "subtype": "task_result", "producer": "child",
        "task": { "kind": "subagent", "id": "child", "assignmentId": "assignment" },
        "outcome": "completed", "text": "Notice", "assetIds": [],
    }))
    .unwrap();
    Notice {
        conversation_id: conversation.into(),
        input_id: input_id.into(),
        content,
        wake_when_idle: wake,
    }
}

#[tokio::test]
async fn a_manual_compaction_streams_its_drafts_and_commits_one_event() {
    let f = fixture(3_000).await;
    f.h.fakes
        .knobs()
        .stream_first
        .extend(["Invalid first checkpoint".to_owned(), "Repair".to_owned()]);
    f.compact().await;
    f.requested(1).await;
    let first = f.operation().unwrap();
    assert_eq!(first.status, Status::Running);
    assert_eq!(first.reason, Reason::Manual);
    let value = serde_json::to_value(&first).unwrap();
    assert_eq!(value.get("executionId"), None);
    assert_eq!(value["headEventId"], f.head.as_str());
    assert!(first.summary_preview.contains("Invalid"));
    assert_eq!(serde_json::to_value(&first.attempt).unwrap(), 1);
    let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
    assert_eq!(snapshot.conversation.status, ConversationStatus::Running);
    let selected = f.h.engine.select_head(&f.id, None).await;
    assert!(selected.unwrap_err().message.contains("compacting"));
    f.compact().await;
    assert_eq!(f.operation().unwrap().id, first.id);
    f.h.engine
        .deliver_notice(notice(&f.id, "system", false))
        .await
        .unwrap();
    let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
    assert_eq!(snapshot.queue.len(), 1);

    f.h.respond(text("Invalid first checkpoint"));
    f.requested(2).await;
    let repaired = f.operation().unwrap();
    assert_eq!(repaired.id, first.id);
    assert!(repaired.revision > first.revision);
    assert!(!repaired.summary_preview.contains("Invalid"));
    f.h.respond(text(&checkpoint()));
    eventually!(f.status() == Some(Status::Completed));
    let completed = f.operation().unwrap();
    assert_eq!(completed.event_id.as_ref(), Some(&first.id));
    assert_eq!(completed.summary_preview, checkpoint().trim());
    for request in f.h.fakes.requests.lock().unwrap().iter() {
        assert_eq!(request.session_id.as_deref(), Some(f.id.as_str()));
    }
    assert_eq!(f.compactions().await, 1);
    let events = f.h.events(&f.id).await;
    assert_eq!(events.last().unwrap().id, first.id);
    assert!(f.transitions().await.is_empty());
    {
        let changes = f.h.fakes.changes.lock().unwrap();
        let appended = changes.iter().position(
            |change| matches!(change, Change::EventAppended { event, .. } if event.id == first.id),
        );
        let terminal = changes.iter().position(|change| {
            matches!(change, Change::CompactionChanged { compaction, .. }
                if compaction.status == Status::Completed)
        });
        assert!(appended.is_some() && terminal > appended);
    }
    f.idle().await;
    f.h.engine.delete_conversation(&f.id).await.unwrap();
    assert!(f.operation().is_none());
}

#[tokio::test]
async fn a_failed_compaction_keeps_its_draft_and_the_head() {
    let f = fixture(3_000).await;
    f.h.fakes
        .knobs()
        .stream_first
        .extend(["Invalid".to_owned(), "Repair draft".to_owned()]);
    f.compact().await;
    f.requested(1).await;
    f.h.respond(text("Invalid first checkpoint"));
    f.requested(2).await;
    assert!(f.operation().unwrap().summary_preview.contains("Repair"));
    f.h.respond(json!({ "throw": "provider down" }));
    eventually!(f.status() == Some(Status::Failed));
    let failed = f.operation().unwrap();
    assert!(failed.summary_preview.contains("Repair"));
    assert!(failed.ended_at.is_some() && failed.error_message.is_some());
    assert_eq!(f.compactions().await, 0);
    let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
    assert_eq!(snapshot.conversation.head_event_id.as_ref(), Some(&f.head));
    f.h.prompt(&f.id, "accepted", "Hello").await;
}

#[tokio::test]
async fn a_cancelled_compaction_keeps_its_draft_and_ignores_late_output() {
    let f = fixture(3_000).await;
    f.h.fakes
        .knobs()
        .stream_first
        .push_back("Invalid".to_owned());
    f.compact().await;
    f.requested(1).await;
    let draft = f.operation().unwrap().summary_preview;
    let from = f.published();
    f.h.engine.stop(&f.id).await.unwrap();
    eventually!(f.status() == Some(Status::Cancelled));
    let stopping = f.h.fakes.changes.lock().unwrap()[from..]
        .iter()
        .any(|change| {
            matches!(change, Change::CompactionChanged { compaction, .. }
            if compaction.status == Status::Stopping)
        });
    assert!(stopping);
    let terminal = f.operation().unwrap();
    assert_eq!(terminal.summary_preview, draft);
    assert!(terminal.ended_at.is_some());
    assert_eq!(f.compactions().await, 0);
    let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
    assert_eq!(snapshot.conversation.head_event_id.as_ref(), Some(&f.head));
    f.h.respond(text(&checkpoint()));
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    assert_eq!(f.operation().unwrap(), terminal);
}

#[tokio::test]
async fn a_stop_right_after_acceptance_settles_the_reserved_operation() {
    let f = fixture(3_000).await;
    f.compact().await;
    f.h.engine.stop(&f.id).await.unwrap();
    eventually!(f.status() == Some(Status::Cancelled));
    assert_eq!(f.compactions().await, 0);
}

#[tokio::test]
async fn automatic_compactions_belong_to_the_running_execution() {
    for (reason, repeats) in [(Reason::Threshold, 6_000), (Reason::Overflow, 1_000)] {
        let f = fixture(repeats).await;
        if reason == Reason::Overflow {
            let mut overflow = response(json!([]));
            overflow["stopReason"] = "error".into();
            overflow["errorMessage"] = "maximum context length exceeded".into();
            overflow["overflow"] = true.into();
            f.h.respond(overflow);
        }
        f.h.engine.continue_run(&f.id).await.unwrap();
        let summary_request = usize::from(reason == Reason::Overflow) + 1;
        f.requested(summary_request).await;
        let operation = f.operation().unwrap();
        assert_eq!(operation.reason, reason);
        assert_eq!(operation.status, Status::Running);
        let started =
            f.h.events(&f.id)
                .await
                .into_iter()
                .find(|event| matches!(event.execution_state(), Some(("started", _))))
                .unwrap();
        let value = serde_json::to_value(&operation).unwrap();
        assert_eq!(value["executionId"], started.id.as_str());
        let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
        assert_eq!(snapshot.conversation.status, ConversationStatus::Running);
        f.h.respond(text(&checkpoint()));
        f.requested(summary_request + 1).await;
        f.h.respond(text("Done"));
        f.idle().await;
        assert_eq!(f.status(), Some(Status::Completed));
        let payload = f.h.payloads(&f.id, "compaction").await.remove(0);
        let details = &payload["details"];
        assert_eq!(details["reason"], serde_json::to_value(reason).unwrap());
        let number = |value: &Value| value.as_u64().unwrap();
        assert!(number(&details["tokensAfter"]) > number(&details["retainedTokens"]));
        assert!(number(&details["tokensAfter"]) < number(&payload["tokensBefore"]));
        assert!(number(&details["compactedMessages"]) > 0);
        assert_eq!(
            details["policy"],
            json!({ "contextWindow": 100_000, "thresholdTokens": 80_000 })
        );
        let starts = f.transitions().await;
        assert_eq!(starts.iter().filter(|name| *name == "started").count(), 1);
    }
}

#[tokio::test]
async fn throttling_is_not_treated_as_overflow() {
    let f = fixture(1_000).await;
    for message in [
        "ThrottlingException: Too many tokens, please wait before trying again.",
        "service unavailable",
    ] {
        let mut failure = response(json!([]));
        failure["stopReason"] = "error".into();
        failure["errorMessage"] = message.into();
        failure["overflow"] = true.into();
        f.h.respond(failure);
        f.h.engine.continue_run(&f.id).await.unwrap();
        f.idle_or_failed().await;
        assert!(f.operation().is_none(), "{message}");
    }
}

impl Fixture {
    async fn idle_or_failed(&self) {
        self.h
            .until(&self.id, |s| {
                s.conversation.status == ConversationStatus::Failed
            })
            .await;
    }
}

#[tokio::test]
async fn a_stop_racing_the_published_checkpoint_keeps_it_completed() {
    let f = fixture(3_000).await;
    let (engine, id) = (f.h.engine.clone(), f.id.clone());
    let runtime = tokio::runtime::Handle::current();
    f.h.fakes.observe(move |change| {
        if let Change::EventAppended { event, .. } = change
            && event.kind == Kind::Compaction
        {
            let (engine, id) = (engine.clone(), id.clone());
            runtime.spawn(async move { engine.stop(&id).await });
        }
    });
    f.compact().await;
    f.requested(1).await;
    f.h.respond(text(&checkpoint()));
    eventually!(f.status() == Some(Status::Completed));
    eventually!(
        f.h.engine
            .snapshot(&f.id)
            .await
            .unwrap()
            .conversation
            .paused
    );
    assert_eq!(f.status(), Some(Status::Completed));
}

#[tokio::test]
async fn inputs_accepted_during_compaction_follow_the_checkpoint_without_idle() {
    let f = fixture(3_000).await;
    f.compact().await;
    f.requested(1).await;
    let from = f.published();
    f.h.prompt(&f.id, "during", "Next").await;
    f.h.engine
        .deliver_notice(notice(&f.id, "notice", true))
        .await
        .unwrap();
    let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
    assert_eq!(snapshot.queue.len(), 2);
    f.h.respond(text(&checkpoint()));
    f.requested(2).await;
    let statuses = f.published_statuses(from);
    assert!(
        statuses
            .iter()
            .all(|status| *status == ConversationStatus::Running),
        "{statuses:?}"
    );
    f.h.respond(text("Done"));
    f.idle().await;
    let events = f.h.events(&f.id).await;
    let at = events
        .iter()
        .position(|event| event.kind == Kind::Compaction)
        .unwrap();
    for input in ["during", "notice"] {
        let found: Vec<usize> = (0..events.len())
            .filter(|&index| events[index].input_id.as_deref() == Some(input))
            .collect();
        assert_eq!(found.len(), 1, "{input}");
        assert!(found[0] > at);
    }
    assert_eq!(f.requests(), 2);
}

#[tokio::test]
async fn a_paused_compaction_runs_alone_and_keeps_pause_and_held_inputs() {
    let f = fixture(3_000).await;
    let held = serde_json::from_value(json!({
        "conversationId": f.id, "inputId": "held", "text": "Held", "source": "user",
        "wakeWhenIdle": false,
    }))
    .unwrap();
    f.h.engine.submit_input(held).await.unwrap();
    f.h.engine.pause(&f.id).await.unwrap();
    f.compact().await;
    f.requested(1).await;
    f.h.respond(text(&checkpoint()));
    f.idle().await;
    let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
    assert!(snapshot.conversation.paused);
    assert_eq!(snapshot.queue.len(), 1);
    assert_eq!(f.requests(), 1);
    assert!(f.transitions().await.is_empty());
}

#[tokio::test]
async fn stop_force_push_and_cancel_drop_a_queued_request() {
    for cancel in ["stop", "forcePush", "cancelCompaction"] {
        let f = fixture(3_000).await;
        f.h.engine.continue_run(&f.id).await.unwrap();
        f.requested(1).await;
        f.compact().await;
        let queued = f.operation().unwrap();
        assert_eq!(queued.status, Status::Queued);
        f.compact().await;
        assert_eq!(f.operation().unwrap().id, queued.id);
        match cancel {
            "stop" => f.h.engine.stop(&f.id).await.unwrap(),
            "forcePush" => f.h.engine.force_push(&f.id).await.unwrap(),
            _ => f.h.engine.cancel_compaction(&f.id),
        }
        assert_eq!(f.status(), Some(Status::Cancelled), "{cancel}");
        f.h.respond(text("Final response"));
        f.idle().await;
        assert_eq!(f.requests(), 1, "{cancel}");
        assert_eq!(f.compactions().await, 0);
    }
}

#[tokio::test]
async fn a_final_turn_request_runs_alone_after_completion() {
    let f = fixture(3_000).await;
    f.h.engine.continue_run(&f.id).await.unwrap();
    f.requested(1).await;
    f.compact().await;
    let from = f.published();
    f.h.respond(text("Final response"));
    f.requested(2).await;
    let value = serde_json::to_value(f.operation().unwrap()).unwrap();
    assert_eq!(value.get("executionId"), None);
    let statuses = f.published_statuses(from);
    assert!(
        statuses
            .iter()
            .all(|status| *status == ConversationStatus::Running),
        "{statuses:?}"
    );
    f.h.respond(text(&checkpoint()));
    f.idle().await;
    let completed = f
        .position(|event| matches!(event.execution_state(), Some(("completed", _))))
        .await;
    let compacted = f.position(|event| event.kind == Kind::Compaction).await;
    assert!(completed.is_some() && compacted > completed);
    assert_eq!(f.requests(), 2);
}

#[tokio::test]
async fn a_turn_boundary_compaction_sits_between_the_inputs_around_it() {
    for fail in [false, true] {
        let f = fixture(3_000).await;
        f.h.fakes.knobs().hold = true;
        f.h.respond(tool_call("tool", "echo", json!({ "text": "Done" })));
        f.h.engine.continue_run(&f.id).await.unwrap();
        eventually!(f.h.fakes.dispatches() == 1);
        f.h.prompt(&f.id, "A", "Before").await;
        f.compact().await;
        f.h.prompt(&f.id, "B", "After").await;
        f.h.fakes.finish_executions();
        // A gets a step of its own; the compaction and B wait for it.
        f.requested(2).await;
        assert_eq!(f.status(), Some(Status::Queued));
        let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
        let waiting: Vec<_> = snapshot.queue.iter().map(|q| q.input_id.as_str()).collect();
        assert_eq!(waiting, ["B"]);
        f.h.respond(text("Answer to A"));
        f.requested(3).await;
        let value = serde_json::to_value(f.operation().unwrap()).unwrap();
        assert!(value["executionId"].is_string());
        f.h.respond(if fail {
            json!({ "throw": "provider down" })
        } else {
            text(&checkpoint())
        });
        f.requested(4).await;
        f.h.respond(text("Done"));
        f.idle().await;
        let expected = if fail {
            Status::Failed
        } else {
            Status::Completed
        };
        assert_eq!(f.status(), Some(expected));
        let a = f
            .position(|event| event.input_id.as_deref() == Some("A"))
            .await;
        let b = f
            .position(|event| event.input_id.as_deref() == Some("B"))
            .await;
        assert!(a.is_some() && b > a);
        if !fail {
            let at = f.position(|event| event.kind == Kind::Compaction).await;
            assert!(a < at && at < b);
        }
        let answers = f.h.payloads(&f.id, "assistant_message").await;
        assert_eq!(answers.len(), 3);
        assert_eq!(f.requests(), 4);
    }
}

#[tokio::test]
async fn a_standalone_compaction_of_a_child_reports_nothing_to_its_parent() {
    let h = Harness::new().await;
    let parent = h.conversation().await;
    let child = h.child(&parent).await;
    let head = history(&h, &child, 3_000).await;
    let f = Fixture { h, id: child, head };
    f.compact().await;
    f.requested(1).await;
    f.h.respond(text(&checkpoint()));
    f.idle().await;
    assert_eq!(f.status(), Some(Status::Completed));
    assert!(f.transitions().await.is_empty());
    let snapshot = f.h.engine.snapshot(&parent).await.unwrap();
    assert!(snapshot.queue.is_empty());
    assert_eq!(f.requests(), 1);
}

#[tokio::test]
async fn a_pending_compaction_passes_pause_without_resuming_a_waiting_execution() {
    let f = fixture(3_000).await;
    f.h.engine.pause(&f.id).await.unwrap();
    let id = f.id.clone();
    f.h.engine
        .unit(move |unit| {
            let execution = unit.start_execution(&id)?;
            unit.transition(&id, "waiting", &execution, Value::Null)?;
            Ok(())
        })
        .await
        .unwrap();
    f.compact().await;
    f.requested(1).await;
    f.h.respond(text(&checkpoint()));
    eventually!(f.status() == Some(Status::Completed));
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    let snapshot = f.h.engine.snapshot(&f.id).await.unwrap();
    assert!(snapshot.conversation.paused);
    let value = serde_json::to_value(f.operation().unwrap()).unwrap();
    assert_eq!(value.get("executionId"), None);
    assert_eq!(f.transitions().await, ["started", "waiting"]);
    assert_eq!(f.requests(), 1);
}

#[tokio::test]
async fn a_prompt_that_starts_a_run_is_answered_before_a_compaction_queued_after_it() {
    let f = fixture(3_000).await;
    let id = f.id.clone();
    // One job, so that the run cannot start between the two requests.
    f.h.engine
        .unit(move |unit| {
            let input = serde_json::from_value(json!({
                "conversationId": id, "inputId": "first", "text": "First", "source": "user",
            }))?;
            unit.submit_input(input)?;
            let next = crate::store::conversations::require(unit.db, &id)?.next_input_sequence;
            unit.engine.queue_compaction(&id, next, None);
            Ok(())
        })
        .await
        .unwrap();
    f.requested(1).await;
    assert_eq!(f.status(), Some(Status::Queued));
    f.h.respond(text("Answer"));
    f.requested(2).await;
    assert_eq!(f.status(), Some(Status::Running));
    f.h.respond(text(&checkpoint()));
    f.idle().await;
    let answer = f.position(|e| e.kind == Kind::AssistantMessage).await;
    let compacted = f.position(|e| e.kind == Kind::Compaction).await;
    assert!(answer.is_some() && compacted > answer);
    assert_eq!(f.requests(), 2);
}

#[tokio::test]
async fn a_prompt_left_by_a_failed_run_goes_before_the_compaction_behind_it() {
    let f = fixture(3_000).await;
    f.h.engine.continue_run(&f.id).await.unwrap();
    f.requested(1).await;
    f.h.prompt(&f.id, "A", "Before").await;
    f.compact().await;
    let mut failure = response(json!([]));
    failure["stopReason"] = "error".into();
    failure["errorMessage"] = "bad request".into();
    f.h.respond(failure);
    f.requested(2).await;
    assert_eq!(f.status(), Some(Status::Queued));
    f.h.respond(text("Answer"));
    f.requested(3).await;
    assert_eq!(f.status(), Some(Status::Running));
    f.h.respond(text(&checkpoint()));
    f.idle().await;
    assert_eq!(f.status(), Some(Status::Completed));
}

#[tokio::test]
async fn a_short_history_has_nothing_to_compact_and_says_so() {
    let f = fixture(10).await;
    let compactable = async |f: &Fixture| f.h.engine.usage(&f.id).await.unwrap().compactable;
    assert_eq!(compactable(&f).await, Some(false));
    f.compact().await;
    eventually!(f.status() == Some(Status::Failed));
    let ended = f.operation().unwrap();
    assert_eq!(ended.nothing_to_compact, Some(true));
    assert!(ended.error_message.unwrap().contains("Nothing to compact"));
    assert_eq!(f.requests(), 0);
    f.idle().await;
    history(&f.h, &f.id, 3_000).await;
    assert_eq!(compactable(&f).await, Some(true));
}
