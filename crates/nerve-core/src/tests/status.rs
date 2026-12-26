//! `input-queue.service.test.ts`, `runtime/status.test.ts` and
//! `storage/conversation-activity.test.ts`.

use super::fakes::Harness;
use crate::change::Change;
use crate::error::Error;
use crate::inputs::{Boundary, Submitted};
use crate::live::Cancel;
use crate::store;
use crate::unit::Unit;
use nerve_contracts::{
    ConversationEventType, ConversationStatus, InputSubmitParams, LlmRepresentation,
};
use serde_json::{Value, json};

/// One database job.
async fn job<T: Send + 'static>(
    h: &Harness,
    work: impl FnOnce(&mut Unit<'_>) -> crate::Result<T> + Send + 'static,
) -> T {
    h.engine.unit(work).await.unwrap()
}

fn input(id: &str, input_id: &str, text: &str, source: &str) -> InputSubmitParams {
    serde_json::from_value(json!({
        "conversationId": id, "inputId": input_id, "text": text, "source": source,
    }))
    .unwrap()
}

fn queued(unit: &mut Unit<'_>, id: &str) -> Vec<String> {
    store::inputs::list(unit.db, id)
        .unwrap()
        .into_iter()
        .map(|row| row.input_id)
        .collect()
}

fn summary(unit: &mut Unit<'_>, id: &str) -> Value {
    let summary = store::conversations::summary(unit.db, id).unwrap().unwrap();
    serde_json::to_value(summary).unwrap()
}

/// The published summaries since `from`.
fn summaries(h: &Harness, from: usize) -> Vec<Value> {
    h.fakes.changes.lock().unwrap()[from..]
        .iter()
        .filter_map(|change| match change {
            Change::ConversationChanged { summary } => Some(serde_json::to_value(summary).unwrap()),
            _ => None,
        })
        .collect()
}

fn published(h: &Harness) -> usize {
    h.fakes.changes.lock().unwrap().len()
}

const TURN: Boundary = Boundary::Turn { execution_id: None };

#[tokio::test]
async fn user_input_resumes_a_paused_conversation_and_is_delivered_once() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    h.fakes.knobs().mute = Some(id.clone());
    h.engine.pause(&id).await.unwrap();
    let before = published(&h);
    let key = id.clone();
    let rolled_back: crate::Result<()> = h
        .engine
        .unit(move |unit| {
            unit.submit_input(input(&key, "input_test", "Hello", "user"))?;
            Err(Error::conflict("rollback"))
        })
        .await;
    assert!(rolled_back.is_err());
    assert_eq!(published(&h), before);
    let key = id.clone();
    job(&h, move |unit| {
        assert!(queued(unit, &key).is_empty());
        assert!(store::conversations::require(unit.db, &key)?.paused);
        Ok(())
    })
    .await;

    let key = id.clone();
    // One job, so the woken run cannot take the queue in between.
    job(&h, move |unit| {
        let request = input(&key, "input_test", "Hello", "user");
        unit.submit_input(request.clone())?;
        let again = unit.submit_input(request.clone())?;
        assert!(matches!(again, Submitted::Queued(_)));
        assert_eq!(queued(unit, &key), ["input_test"]);
        let conflict = unit
            .submit_input(input(&key, "input_test", "Conflicting", "user"))
            .unwrap_err();
        assert!(conflict.message.contains("different content"));
        assert!(!store::conversations::require(unit.db, &key)?.paused);
        assert_eq!(summary(unit, &key)["childCount"], 0);
        assert!(unit.has_deliverable(&key, &TURN)?);
        let position = store::conversations::require(unit.db, &key)?.next_input_sequence;
        unit.submit_input(input(&key, "input_later", "Later", "user"))?;
        unit.deliver(&key, &TURN, Some(position))?;
        assert_eq!(queued(unit, &key), ["input_later"]);
        unit.deliver(&key, &TURN, None)?;
        assert!(queued(unit, &key).is_empty());
        assert_eq!(unit.submit_input(request)?, Submitted::Delivered);
        assert!(
            unit.submit_input(input(&key, "input_test", "Conflicting", "user"))
                .is_err()
        );
        Ok(())
    })
    .await;
    let delivered: Vec<Value> = h.payloads(&id, "user_message").await;
    assert_eq!(delivered[0]["text"], "Hello");
    let last = summaries(&h, before);
    assert!(last.iter().any(|row| row["paused"] == false));
}

#[tokio::test]
async fn empty_queues_deliver_and_publish_nothing() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let before = published(&h);
    let key = id.clone();
    job(&h, move |unit| {
        let start = Boundary::ExecutionStart {
            execution_id: "evt_execution".into(),
        };
        for boundary in [TURN, start] {
            assert!(!unit.has_deliverable(&key, &boundary)?);
            unit.deliver(&key, &boundary, None)?;
        }
        Ok(())
    })
    .await;
    assert_eq!(published(&h), before);
    assert!(h.events(&id).await.is_empty());
}

fn execution(
    unit: &mut Unit<'_>,
    id: &str,
    transition: &str,
    execution_id: &str,
) -> crate::Result<crate::Event> {
    let mut payload = json!({ "subtype": "execution_state", "transition": transition });
    if !execution_id.is_empty() {
        payload["executionId"] = execution_id.into();
    }
    match transition {
        "failed" => payload["failure"] = json!({ "message": "failed" }),
        "retrying" => {
            payload["retry"] =
                json!({ "attempt": 1, "maxAttempts": 3, "delayMs": 100, "error": "retry" });
        }
        _ => {}
    }
    unit.append_event(
        id,
        ConversationEventType::SystemEvent,
        LlmRepresentation::None,
        None,
        None,
        payload,
    )
}

#[tokio::test]
async fn the_latest_execution_follows_the_append_order_not_the_head() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let key = id.clone();
    job(&h, move |unit| {
        assert!(store::events::latest_execution(unit.db, &key)?.is_none());
        assert_eq!(store::events::last_sequence(unit.db, &key)?, 0);
        let started = execution(unit, &key, "started", "")?;
        let failed = execution(unit, &key, "failed", &started.id)?;
        store::conversations::modify(unit.db, &key, |conversation| {
            conversation.head_event_id = Some(started.id.clone());
        })?;
        unit.append_event(
            &key,
            ConversationEventType::UserMessage,
            LlmRepresentation::User,
            None,
            None,
            json!({
                "text": "later", "originalText": "later", "acceptedAt": started.created_at,
                "source": "user", "senderConversationId": null,
            }),
        )?;
        let latest = store::events::latest_execution(unit.db, &key)?;
        assert_eq!(latest.map(|event| event.id), Some(failed.id));
        assert_eq!(unit.open_execution_id(&key)?, None);
        assert_eq!(store::events::last_sequence(unit.db, &key)?, 3);
        assert!(store::events::latest_execution(unit.db, "missing")?.is_none());
        Ok(())
    })
    .await;
}

fn refreshed(unit: &mut Unit<'_>, id: &str) -> ConversationStatus {
    assert!(unit.refresh(id, true));
    let row = store::conversations::require(unit.db, id).unwrap();
    let sequence = store::events::last_sequence(unit.db, id).unwrap();
    assert_eq!(row.status_event_sequence, sequence);
    row.status
}

#[tokio::test]
async fn the_status_follows_executions_clearing_and_open_calls() {
    use ConversationStatus as Status;
    let h = Harness::new().await;
    let id = h.conversation().await;
    let call = h.insert_command(&id, "echo", "x").await;
    let row = h.call(&call).await.unwrap();
    let key = id.clone();
    let inserted = call.clone();
    job(&h, move |unit| {
        store::tool_calls::delete(unit.db, &inserted)?;
        assert_eq!(refreshed(unit, &key), Status::Idle);
        let started = execution(unit, &key, "started", "")?;
        assert_eq!(unit.open_execution_id(&key)?, Some(started.id.clone()));
        assert_eq!(refreshed(unit, &key), Status::Running);
        for transition in ["waiting", "retrying"] {
            execution(unit, &key, transition, &started.id)?;
            assert_eq!(unit.open_execution_id(&key)?, Some(started.id.clone()));
            assert_eq!(refreshed(unit, &key), Status::Running);
        }
        for (transition, expected) in [
            ("completed", Status::Idle),
            ("cancelled", Status::Idle),
            ("failed", Status::Failed),
            ("interrupted", Status::Interrupted),
        ] {
            execution(unit, &key, transition, &started.id)?;
            assert_eq!(unit.open_execution_id(&key)?, None);
            assert_eq!(refreshed(unit, &key), expected, "{transition}");
        }
        store::conversations::modify(unit.db, &key, |conversation| {
            conversation.status_cleared_at = Some("9999-01-01T00:00:00.000Z".into());
        })?;
        assert_eq!(refreshed(unit, &key), Status::Idle);
        store::conversations::modify(unit.db, &key, |conversation| {
            conversation.status_cleared_at = Some("2000-01-01T00:00:00.000Z".into());
        })?;
        execution(unit, &key, "failed", &started.id)?;
        assert_eq!(refreshed(unit, &key), Status::Failed);
        store::tool_calls::insert(unit.db, &row)?;
        Ok(())
    })
    .await;
    for (state, expected) in [
        ("awaiting_approval", Status::Waiting),
        ("awaiting_input", Status::Waiting),
        ("running", Status::Running),
    ] {
        h.patch_call(&call, json!({ "state": state })).await;
        let key = id.clone();
        assert_eq!(
            job(&h, move |unit| Ok(refreshed(unit, &key))).await,
            expected
        );
    }
}

#[tokio::test]
async fn a_held_slot_stays_running_until_it_is_released() {
    use ConversationStatus as Status;
    let h = Harness::new().await;
    let id = h.conversation().await;
    let hold = || {
        let (_sender, done) = tokio::sync::watch::channel(());
        h.engine.live().slots.insert(
            id.clone(),
            crate::live::Slot {
                cancel: Cancel::default(),
                done,
            },
        );
    };
    let release = || {
        h.engine.live().slots.remove(&id);
    };
    let status = || {
        let key = id.clone();
        job(&h, move |unit| Ok(refreshed(unit, &key)))
    };
    hold();
    assert_eq!(status().await, Status::Running);
    release();
    assert_eq!(status().await, Status::Idle);
    hold();
    let key = id.clone();
    job(&h, move |unit| {
        execution(unit, &key, "failed", "execution").map(drop)
    })
    .await;
    assert_eq!(status().await, Status::Running);
    release();
    assert_eq!(status().await, Status::Failed);
}

#[tokio::test]
async fn clearing_a_failure_publishes_one_summary_and_hides_no_later_one() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let fail = || {
        let key = id.clone();
        job(&h, move |unit| {
            execution(unit, &key, "failed", "execution")?;
            unit.refresh(&key, true);
            Ok(())
        })
    };
    let status = || async { h.engine.snapshot(&id).await.unwrap().conversation.status };
    fail().await;
    assert_eq!(status().await, ConversationStatus::Failed);
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let before = published(&h);
    let patch = serde_json::from_value(json!({ "clearStatus": true })).unwrap();
    h.engine.update_conversation(&id, patch).await.unwrap();
    let changed = summaries(&h, before);
    assert_eq!(published(&h) - before, 1);
    assert_eq!(changed[0]["status"], "idle");
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    fail().await;
    assert_eq!(status().await, ConversationStatus::Failed);
}

/// A root, its child and grandchild.
async fn family() -> (Harness, [String; 3]) {
    let h = Harness::new().await;
    let root = h.conversation().await;
    let child = h.child(&root).await;
    let grandchild = h.child(&child).await;
    (h, [root, child, grandchild])
}

#[tokio::test]
async fn pending_work_covers_commands_and_waking_inputs_of_descendants() {
    let (h, [root, child, grandchild]) = family().await;
    job(&h, move |unit| {
        let pending = |unit: &mut Unit<'_>| summary(unit, &root)["pendingWork"] == true;
        let pause = |unit: &mut Unit<'_>, paused| {
            store::conversations::modify(unit.db, &grandchild, |row| row.paused = paused)
        };
        let set = |unit: &mut Unit<'_>, id: &str, status| {
            store::conversations::modify(unit.db, id, |row| row.status = status)
        };
        assert!(!pending(unit));
        let mut bash: nerve_contracts::AsyncBash = serde_json::from_value(json!({
            "id": "bash", "conversationId": grandchild, "toolCallId": "tool",
            "command": "echo hi", "workingDirectory": "/tmp", "processRef": null,
            "status": "running", "exitCode": null,
            "startedAt": "2026-10-10T00:00:00.000Z", "finishedAt": null,
        }))?;
        store::async_bash::insert(unit.db, &bash)?;
        assert!(pending(unit));
        pause(unit, true)?;
        assert!(pending(unit), "pause does not hide a running command");
        bash.status = nerve_contracts::AsyncBashStatus::Completed;
        bash.exit_code = Some(0);
        store::async_bash::update(unit.db, &bash)?;
        assert!(!pending(unit));
        let wake: InputSubmitParams = serde_json::from_value(json!({
            "conversationId": grandchild, "inputId": "wake", "source": "parent_conversation",
            "senderConversationId": child, "text": "Resume", "wakeWhenIdle": true,
        }))?;
        unit.submit_input(wake)?;
        assert!(!pending(unit), "a paused wake input does not resume work");
        pause(unit, false)?;
        assert!(pending(unit));
        let project = store::conversations::require(unit.db, &root)?.project_id;
        let listed = store::conversations::list(unit.db, &project, None)?.0;
        assert!(listed[0].pending_work);
        unit.deliver(&grandchild, &TURN, None)?;
        assert!(!pending(unit));
        let mut silent = input(&root, "silent", "Not waking", "user");
        silent.wake_when_idle = Some(false);
        unit.submit_input(silent)?;
        assert!(!pending(unit));
        for status in [ConversationStatus::Running, ConversationStatus::Waiting] {
            set(unit, &grandchild, status)?;
            assert!(pending(unit));
        }
        set(unit, &grandchild, ConversationStatus::Idle)?;
        set(unit, &root, ConversationStatus::Running)?;
        assert!(!pending(unit), "own status is not pending work");
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn the_oldest_pending_input_names_its_conversation() {
    let (h, [root, _, grandchild]) = family().await;
    let older = h.insert_command(&grandchild, "bash", "x").await;
    let newer = h.insert_command(&root, "bash", "x").await;
    for (id, at) in [
        (&older, "2026-10-10T00:00:00.000Z"),
        (&newer, "2026-10-11T00:00:00.000Z"),
    ] {
        h.patch_call(id, json!({ "state": "awaiting_approval", "updatedAt": at }))
            .await;
    }
    let pending = || {
        let root = root.clone();
        job(&h, move |unit| {
            Ok(summary(unit, &root)["pendingInput"].clone())
        })
    };
    let title = h
        .engine
        .snapshot(&grandchild)
        .await
        .unwrap()
        .conversation
        .title;
    assert_eq!(
        pending().await,
        json!({
            "conversationId": grandchild, "conversationTitle": title,
            "toolCallId": older, "kind": "approval",
        })
    );
    let project = h.project_id.clone();
    let listed = h.engine.list_conversations(&project, None).await.unwrap();
    assert_eq!(
        serde_json::to_value(&listed[0]).unwrap()["pendingInput"],
        pending().await
    );
    h.patch_call(
        &older,
        json!({
            "state": "awaiting_input",
            "interaction": { "kind": "user_input", "request": {
                "questions": [{ "id": "question", "question": "Continue?" }],
            } },
        }),
    )
    .await;
    assert_eq!(pending().await["kind"], "user_input");
    for (id, expected) in [(older, Value::from(newer.clone())), (newer, Value::Null)] {
        job(&h, move |unit| store::tool_calls::delete(unit.db, &id)).await;
        let found = pending().await;
        assert_eq!(
            found.get("toolCallId").cloned().unwrap_or(Value::Null),
            expected
        );
    }
}

#[tokio::test]
async fn a_child_publishes_its_ancestors_and_stays_pending_until_its_report_is_read() {
    let (h, [root, child, grandchild]) = family().await;
    // Like the reference's test, no scheduler: the report stays queued in an idle parent.
    h.engine.set_enabled(false);
    let before = published(&h);
    let key = grandchild.clone();
    let started = job(&h, move |unit| unit.start_execution(&key)).await;
    let changed = summaries(&h, before);
    let ids: Vec<&Value> = changed.iter().map(|row| &row["id"]).collect();
    assert_eq!(ids, [grandchild.as_str(), child.as_str(), root.as_str()]);
    assert_eq!(changed[2]["pendingWork"], true);
    let before = published(&h);
    let (top, middle) = (root.clone(), child.clone());
    job(&h, move |unit| {
        unit.transition(&grandchild, "completed", &started, Value::Null)?;
        assert_eq!(summary(unit, &top)["pendingWork"], true);
        unit.deliver(&middle, &TURN, None)?;
        assert_eq!(summary(unit, &top)["pendingWork"], false);
        Ok(())
    })
    .await;
    // Published when the job committed, before the woken child ran.
    let published = summaries(&h, before);
    let top = published.iter().rfind(|row| row["id"] == root.as_str());
    assert_eq!(top.unwrap()["pendingWork"], false);
}

#[tokio::test]
async fn an_agent_summary_change_republishes_the_row_and_its_ancestors() {
    let (h, [root, child, grandchild]) = family().await;
    let before = published(&h);
    h.engine.publish_agent_summary(&grandchild).await.unwrap();
    let ids: Vec<Value> = summaries(&h, before)
        .into_iter()
        .map(|row| row["id"].clone())
        .collect();
    assert_eq!(ids, [grandchild.as_str(), child.as_str(), root.as_str()]);
    let before = published(&h);
    h.engine
        .publish_agent_summary("conv_unknown")
        .await
        .unwrap();
    assert_eq!(published(&h), before);
}
