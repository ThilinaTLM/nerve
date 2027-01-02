//! `storage/`: the working directory, event pages, the tree, usage, parent prompts and the
//! isolation of damaged conversations.

use super::fakes::Harness;
use crate::change::Change;
use crate::inputs::Boundary;
use crate::store::{self, events::NewEvent};
use crate::unit::Unit;
use crate::{Configure, HistoryPage};
use nerve_contracts::{ConversationEventType as Kind, LlmRepresentation, QueuedInput};
use serde_json::{Value, json};

async fn job<T: Send + 'static>(
    h: &Harness,
    work: impl FnOnce(&mut Unit<'_>) -> crate::Result<T> + Send + 'static,
) -> T {
    h.engine.unit(work).await.unwrap()
}

async fn sql(h: &Harness, statements: String) {
    job(h, move |unit| {
        unit.db.execute_batch(&format!(
            "PRAGMA ignore_check_constraints=ON; {statements}; PRAGMA ignore_check_constraints=OFF"
        ))?;
        Ok(())
    })
    .await;
}

fn append(
    unit: &mut Unit<'_>,
    conversation_id: &str,
    id: &str,
    previous: Option<&str>,
    kind: Kind,
    payload: Value,
) -> crate::Result<crate::Event> {
    store::events::append(
        unit.db,
        NewEvent {
            id: id.into(),
            conversation_id: conversation_id.into(),
            previous_event_id: Some(previous.map(str::to_owned)),
            kind,
            llm_representation: LlmRepresentation::User,
            turn_id: None,
            input_id: None,
            payload,
            created_at: at(1),
        },
    )
}

fn at(second: u32) -> String {
    format!("2026-10-10T00:00:{second:02}.000Z")
}

fn message(text: &str, source: &str, sender: Value) -> Value {
    json!({
        "text": text, "originalText": text, "source": source,
        "senderConversationId": sender,
    })
}

/// A row written past the event schema, as the reference's narrow fixtures are.
fn raw(
    unit: &mut Unit<'_>,
    conversation_id: &str,
    id: &str,
    previous: Option<&str>,
    kind: Kind,
    payload: Value,
) -> crate::Result<()> {
    let kind = serde_json::to_value(kind)?;
    unit.db.execute(
        "INSERT INTO conversation_event (id, conversation_id, sequence, previous_event_id, \
         event_type, llm_representation, payload, created_at) VALUES (?1, ?2, \
         (SELECT COALESCE(MAX(sequence), 0) + 1 FROM conversation_event WHERE conversation_id = ?2), \
         ?3, ?4, 'user', ?5, ?6)",
        nerve_storage::db::rusqlite::params![
            id,
            conversation_id,
            previous,
            kind.as_str(),
            payload.to_string(),
            at(1)
        ],
    )?;
    Ok(())
}

async fn hello(h: &Harness, conversation: &str) {
    let id = conversation.to_owned();
    job(h, move |unit| {
        let event = format!("event-{id}");
        append(
            unit,
            &id,
            &event,
            None,
            Kind::UserMessage,
            message("hello", "user", Value::Null),
        )
    })
    .await;
}

/// The failures reported for conversations, as `id: operation`.
fn failures(h: &Harness) -> Vec<(String, String)> {
    h.fakes
        .knobs()
        .unreadable
        .iter()
        .map(|entry| {
            let mut parts = entry.splitn(3, ": ");
            let id = parts.next().unwrap().to_owned();
            (id, parts.next().unwrap().to_owned())
        })
        .collect()
}

fn failed_ids(h: &Harness) -> Vec<String> {
    let mut ids: Vec<String> = failures(h).into_iter().map(|(id, _)| id).collect();
    ids.sort();
    ids.dedup();
    ids
}

#[tokio::test]
async fn configuring_saves_the_context_first_and_keeps_the_directory_usable() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let patch = |instructions: Option<&str>, directory: &str| Configure {
        context: crate::ports::ContextPatch {
            system_prompt: None,
            instructions: instructions.map(|text| Some(text.into())),
        },
        working_directory: Some(directory.into()),
    };
    let directory = || async {
        let snapshot = h.engine.snapshot(&id).await.unwrap();
        serde_json::to_value(snapshot.config).unwrap()["workingDirectory"].clone()
    };
    let before = h.fakes.changes.lock().unwrap().len();
    let saved = h
        .engine
        .configure(&id, patch(Some("local"), "/new"))
        .await
        .unwrap();
    let saved = serde_json::to_value(saved).unwrap();
    assert_eq!(saved["workingDirectory"], "/new");
    assert_eq!(h.fakes.changes.lock().unwrap().len() - before, 2);
    h.fakes.knobs().context_error = Some("JSON unavailable".into());
    let error = h
        .engine
        .configure(&id, patch(Some("lost"), "/not-saved"))
        .await
        .unwrap_err();
    assert!(error.message.contains("JSON unavailable"));
    assert_eq!(directory().await, "/new");
    h.engine
        .configure(&id, patch(None, "/still-usable"))
        .await
        .unwrap();
    assert_eq!(directory().await, "/still-usable");
}

#[tokio::test]
async fn pages_stop_at_the_byte_limit_omit_agent_projections_and_make_progress() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let conversation = id.clone();
    job(&h, move |unit| {
        let mut previous: Option<String> = None;
        for (index, length) in [3 << 20, 1 << 20, 1 << 20, 1 << 20].into_iter().enumerate() {
            let event = format!("page-{index}");
            // The head is validated, so the rows are complete.
            let payload = json!({
                "toolCallId": "tool_1", "providerCallId": null, "toolName": "bash",
                "arguments": {}, "origin": "user", "assistantEventId": null,
                "contentIndex": null, "outcome": "completed",
                "agentProjection": [{ "type": "text", "text": "hidden" }],
                "userProjection": { "argsPreview": {}, "resultPreview": "x".repeat(length) },
                "supervision": null, "interactionResolution": null,
                "resolutionRequestId": null, "assetIds": [],
            });
            raw(
                unit,
                &conversation,
                &event,
                previous.as_deref(),
                Kind::ToolCallResponse,
                payload,
            )?;
            previous = Some(event);
        }
        store::conversations::modify(unit.db, &conversation, |row| {
            row.head_event_id = previous.clone();
        })?;
        Ok(())
    })
    .await;
    let page = |before: Option<&str>| HistoryPage {
        head_event_id: None,
        before_event_id: before.map(str::to_owned),
        limit: Some(10),
    };
    let first = h.engine.history_page(&id, page(None)).await.unwrap();
    assert_eq!(first.len(), 2);
    assert_eq!(first[0].id, "page-3");
    assert!(first[0].payload.get("agentProjection").is_none());
    // A row over the limit still comes, alone.
    let large = h
        .engine
        .history_page(&id, page(Some("page-1")))
        .await
        .unwrap();
    assert_eq!(large.len(), 1);
    assert_eq!(large[0].id, "page-0");
    // A page starts right after its cursor and ends at its limit.
    let one = HistoryPage {
        limit: Some(1),
        ..page(Some("page-3"))
    };
    let middle = h.engine.history_page(&id, one).await.unwrap();
    assert_eq!(middle.len(), 1);
    assert_eq!(middle[0].id, "page-2");
    let unknown = h.engine.history_page(&id, page(Some("nowhere"))).await;
    assert!(unknown.unwrap().is_empty());
    let empty = h
        .engine
        .history_page(&id, page(Some("page-0")))
        .await
        .unwrap();
    assert!(empty.is_empty());
}

#[tokio::test]
async fn the_tree_lists_every_branch_without_cache_refreshes() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let other = h.conversation().await;
    let conversation = id.clone();
    job(&h, move |unit| {
        let c = conversation.as_str();
        let mut add =
            |id: &str, previous, kind, payload| raw(unit, c, id, previous, kind, payload).map(drop);
        let ask = json!({ "text": "expanded", "originalText": "Two\nlines" });
        add("ask", None, Kind::UserMessage, ask)?;
        let reply = json!({ "content": [
            { "type": "thinking", "thinking": "secret" },
            { "type": "text", "text": "First" },
            { "type": "toolCall", "id": "t", "name": "bash", "arguments": {} },
            { "type": "text", "text": "Second" },
        ] });
        add("reply", Some("ask"), Kind::AssistantMessage, reply)?;
        let warm = json!({ "subtype": "cache_warm" });
        add("warm", Some("reply"), Kind::SystemEvent, warm)?;
        let on = json!({ "originalText": "On" });
        add("next", Some("warm"), Kind::UserMessage, on)?;
        let branch = json!({ "originalText": "Other" });
        add("other", Some("reply"), Kind::UserMessage, branch)?;
        let summary = json!({ "summary": "So far", "tokensBefore": 9 });
        add("compacted", Some("other"), Kind::Compaction, summary)?;
        let elsewhere = json!({ "originalText": "No" });
        raw(
            unit,
            &other,
            "elsewhere",
            None,
            Kind::UserMessage,
            elsewhere,
        )?;
        Ok(())
    })
    .await;
    let nodes = h.engine.tree(&id).await.unwrap();
    let node = |id: &str, previous: Value, kind: &str, text: &str, calls: u64| {
        json!({
            "id": id, "previousEventId": previous, "type": kind, "text": text,
            "toolCalls": calls, "createdAt": at(1),
        })
    };
    assert_eq!(
        serde_json::to_value(nodes).unwrap(),
        json!([
            node("ask", Value::Null, "user_message", "Two\nlines", 0),
            node(
                "reply",
                "ask".into(),
                "assistant_message",
                "First\n\nSecond",
                1
            ),
            node("next", "reply".into(), "user_message", "On", 0),
            node("other", "reply".into(), "user_message", "Other", 0),
            node("compacted", "other".into(), "compaction", "So far", 0),
        ])
    );
}

#[tokio::test]
async fn usage_covers_every_branch_and_agent_once() {
    let h = Harness::new().await;
    assert!(h.engine.usage("missing").await.is_err());
    let lead = h.conversation().await;
    let child = h.child(&lead).await;
    let nested = h.child(&child).await;
    let _empty = h.child(&lead).await;
    let unrelated = h.conversation().await;
    let usage = || async { serde_json::to_value(h.engine.usage(&lead).await.unwrap()).unwrap() };
    assert_eq!(usage().await["subagentCount"], 3);
    assert_eq!(usage().await["total"]["totalTokens"], 0);
    let spent = json!({ "usage": {
        "input": 10, "output": 5, "cacheRead": 3, "cacheWrite": 2, "cacheWrite1h": 2,
        "reasoning": 4, "totalTokens": 999, "cost": { "total": 0.25 },
    } });
    for (event, conversation) in [
        ("old-branch", &lead),
        ("new-branch", &lead),
        ("completed", &child),
        ("failed", &nested),
        ("other", &unrelated),
    ] {
        let (event, conversation, payload) = (event, conversation.clone(), spent.clone());
        job(&h, move |unit| {
            raw(
                unit,
                &conversation,
                event,
                None,
                Kind::AssistantMessage,
                payload,
            )
        })
        .await;
    }
    let (key, payload) = (lead.clone(), spent.clone());
    job(&h, move |unit| {
        let mut notice = payload.clone();
        notice["subtype"] = "notification".into();
        raw(unit, &key, "non-response", None, Kind::Compaction, payload)?;
        raw(unit, &key, "notice", None, Kind::SystemEvent, notice)
    })
    .await;
    let own = json!({
        "responseCount": 2, "input": 20, "output": 10, "cacheRead": 6, "cacheWrite": 4,
        "totalTokens": 40, "cost": 0.5, "cacheWarmCount": 0, "cacheWarmCost": 0.0,
    });
    let found = usage().await;
    for key in ["own", "subagents"] {
        for (name, value) in own.as_object().unwrap() {
            assert_eq!(found[key][name].as_f64(), value.as_f64(), "{key}.{name}");
        }
    }
    assert_eq!(found["total"]["totalTokens"], 80);
    assert_eq!(found["total"]["responseCount"], 4);
    assert_eq!(found["total"]["cost"].as_f64(), Some(1.0));
    let of_child = serde_json::to_value(h.engine.usage(&child).await.unwrap()).unwrap();
    assert_eq!(of_child["subagentCount"], 1);
    assert_eq!(of_child["total"]["totalTokens"], 40);
    sql(
        &h,
        format!(
            "DELETE FROM conversation_event WHERE conversation_id = '{nested}'; \
             DELETE FROM conversation WHERE id = '{nested}'"
        ),
    )
    .await;
    assert_eq!(usage().await["subagentCount"], 2);
    assert_eq!(usage().await["total"]["totalTokens"], 60);
    let warm = json!({ "subtype": "cache_warm", "usage": {
        "input": 0, "output": 1, "cacheRead": 30, "cacheWrite": 0, "cost": { "total": 0.05 },
    } });
    let key = lead.clone();
    job(&h, move |unit| {
        raw(unit, &key, "warm", None, Kind::SystemEvent, warm)
    })
    .await;
    let own = usage().await["own"].clone();
    assert_eq!(own["responseCount"], 2);
    assert_eq!(own["cacheWarmCount"], 1);
    assert_eq!(own["cacheWarmCost"].as_f64(), Some(0.05));
    assert_eq!(own["cacheRead"], 6);
    assert_eq!(own["cost"].as_f64(), Some(0.55));
}

fn prompt_row(child: &str, parent: &str, input_id: &str, accepted: String) -> QueuedInput {
    serde_json::from_value(json!({
        "inputId": input_id, "conversationId": child, "acceptanceSequence": 0,
        "source": "parent_conversation", "senderConversationId": parent,
        "content": "Follow-up", "deliveryTarget": "next_turn", "targetExecutionId": null,
        "wakeWhenIdle": true, "acceptedAt": accepted,
    }))
    .unwrap()
}

#[tokio::test]
async fn the_last_parent_prompt_survives_delivery_and_ignores_other_activity() {
    let h = Harness::new().await;
    let parent = h.conversation().await;
    let child = h.child(&parent).await;
    let (top, key) = (parent.clone(), child.clone());
    job(&h, move |unit| {
        let prompted = |unit: &mut Unit<'_>, id: &str| {
            let summary = store::conversations::summary(unit.db, id).unwrap().unwrap();
            summary.last_parent_prompt_at.flatten()
        };
        assert_eq!(prompted(unit, &key), None);
        // Historical prompts have no acceptance time: the message time counts.
        let mut first = message(
            "First assignment",
            "parent_conversation",
            top.clone().into(),
        );
        let event = append(
            unit,
            &key,
            "historical",
            None,
            Kind::UserMessage,
            first.take(),
        )?;
        assert_eq!(prompted(unit, &key), Some(event.created_at));
        let row = prompt_row(&key, &top, "follow-up", at(3));
        store::inputs::insert(unit.db, row)?;
        assert_eq!(prompted(unit, &key), Some(at(3)));
        unit.deliver(&key, &Boundary::Turn { execution_id: None }, None)?;
        assert!(store::inputs::list(unit.db, &key)?.is_empty());
        assert_eq!(prompted(unit, &key), Some(at(3)));
        let direct = message("Direct", "user", Value::Null);
        append(unit, &key, "direct-user", None, Kind::UserMessage, direct)?;
        store::conversations::modify(unit.db, &key, |row| row.updated_at = at(5))?;
        assert_eq!(prompted(unit, &key), Some(at(3)));
        let project = store::conversations::require(unit.db, &top)?.project_id;
        let listed = store::conversations::list(unit.db, &project, Some(&top))?.0;
        assert_eq!(
            listed[0].last_parent_prompt_at.clone().flatten(),
            Some(at(3))
        );
        assert_eq!(prompted(unit, &top), None);
        Ok(())
    })
    .await;
    h.fakes.knobs().mute = Some(child.clone());
    let before = h.fakes.changes.lock().unwrap().len();
    let input = serde_json::from_value(json!({
        "conversationId": child, "inputId": "live-follow-up", "text": "More work",
        "source": "parent_conversation", "senderConversationId": parent,
    }))
    .unwrap();
    let crate::Submitted::Queued(queued) = h.engine.submit_input(input).await.unwrap() else {
        panic!("expected a queued input");
    };
    let changes = h.fakes.changes.lock().unwrap();
    let summary = changes[before..]
        .iter()
        .find_map(|change| match change {
            Change::ConversationChanged { summary } => Some(summary),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        summary.last_parent_prompt_at.clone().flatten(),
        Some(queued.accepted_at)
    );
}

async fn listed(h: &Harness) -> Vec<String> {
    let project = h.project_id.clone();
    let mut ids: Vec<String> = h
        .engine
        .list_conversations(&project, None)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.id)
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn a_list_leaves_out_invalid_rows_and_tolerates_damaged_json() {
    let h = Harness::new().await;
    let bad_row = h.conversation().await;
    let bad_event = h.conversation().await;
    let healthy = h.conversation().await;
    hello(&h, &bad_event).await;
    sql(
        &h,
        format!(
            "UPDATE conversation SET status='corrupt' WHERE id='{bad_row}'; \
             UPDATE conversation_event SET payload='{{' WHERE conversation_id='{bad_event}'"
        ),
    )
    .await;
    assert_eq!(listed(&h).await, [bad_event.clone(), healthy.clone()]);
    assert_eq!(failures(&h), [(bad_row.clone(), "list".to_owned())]);
    let key = bad_event.clone();
    let summary = h
        .db(move |db| store::conversations::summary(db, &key).unwrap().unwrap())
        .await;
    assert_eq!(summary.last_parent_prompt_at.flatten(), None);
    let key = bad_event.clone();
    let parses = h
        .db(move |db| store::events::validate(db, &key).is_ok())
        .await;
    assert!(!parses);

    let waiting = h.conversation().await;
    let call = h.insert_command(&waiting, "bash", "x").await;
    sql(
        &h,
        format!("UPDATE tool_call SET state='awaiting_input', interaction='{{' WHERE id='{call}'"),
    )
    .await;
    assert_eq!(listed(&h).await, [bad_event, healthy]);
    assert!(failed_ids(&h).contains(&waiting));
}

#[tokio::test]
async fn a_broken_ancestor_keeps_the_others_publishing() {
    let h = Harness::new().await;
    let root = h.conversation().await;
    let broken = h.child(&root).await;
    let child = h.child(&broken).await;
    sql(
        &h,
        format!("UPDATE conversation SET status='corrupt' WHERE id='{broken}'"),
    )
    .await;
    let before = h.fakes.changes.lock().unwrap().len();
    let key = child.clone();
    job(&h, move |unit| {
        unit.publish_summary(&key);
        Ok(())
    })
    .await;
    let published: Vec<String> = h.fakes.changes.lock().unwrap()[before..]
        .iter()
        .filter_map(|change| match change {
            Change::ConversationChanged { summary } => Some(summary.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(published, [child, root]);
    assert_eq!(failures(&h)[0].0, broken);
    let key = broken.clone();
    assert!(!job(&h, move |unit| Ok(unit.refresh(&key, true))).await);
    assert_eq!(failures(&h).last().unwrap().1, "status.refresh");
}

fn queue_row(conversation: &str, input_id: &str) -> QueuedInput {
    serde_json::from_value(json!({
        "inputId": input_id, "conversationId": conversation, "acceptanceSequence": 0,
        "source": "user", "senderConversationId": null, "content": "go",
        "deliveryTarget": "next_turn", "targetExecutionId": null, "wakeWhenIdle": true,
        "acceptedAt": at(1),
    }))
    .unwrap()
}

#[tokio::test]
async fn recovery_leaves_damaged_conversations_alone_and_recovers_the_rest() {
    let mut h = Harness::new().await;
    let mut ids = Vec::new();
    for _ in 0..6 {
        ids.push(h.conversation().await);
    }
    let [bad_row, bad_event, bad_type, healthy, wake_fails, last] =
        <[String; 6]>::try_from(ids).unwrap();
    hello(&h, &bad_event).await;
    hello(&h, &bad_type).await;
    for id in [
        &bad_row,
        &bad_event,
        &bad_type,
        &healthy,
        &wake_fails,
        &last,
    ] {
        let row = queue_row(id, &format!("input-{id}"));
        job(&h, move |unit| {
            store::inputs::insert(unit.db, row)?;
            Ok(())
        })
        .await;
    }
    sql(
        &h,
        format!(
            "UPDATE conversation SET status='corrupt' WHERE id='{bad_row}'; \
             UPDATE conversation_event SET payload='{{' WHERE conversation_id='{bad_event}'; \
             UPDATE conversation_event SET event_type='unknown' WHERE conversation_id='{bad_type}'; \
             UPDATE input_queue SET content='{{' WHERE conversation_id='{wake_fails}'"
        ),
    )
    .await;
    h.restart().await;
    // The healthy ones are woken and take their input.
    for id in [&healthy, &last] {
        for _ in 0..1000 {
            if !h.payloads(id, "user_message").await.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert_eq!(h.payloads(id, "user_message").await.len(), 1);
    }
    let mut expected = [bad_row.clone(), bad_event.clone(), bad_type, wake_fails];
    expected.sort();
    assert_eq!(failed_ids(&h), expected);
    let (row, event) = (bad_row, bad_event);
    let (status, sequence): (String, i64) = h
        .db(move |db| {
            let status = db
                .query_row(
                    "SELECT status FROM conversation WHERE id = ?",
                    [&row],
                    |r| r.get(0),
                )
                .unwrap();
            let sequence = db
                .query_row(
                    "SELECT status_event_sequence FROM conversation WHERE id = ?",
                    [&event],
                    |r| r.get(0),
                )
                .unwrap();
            (status, sequence)
        })
        .await;
    assert_eq!((status.as_str(), sequence), ("corrupt", 0));
}

#[tokio::test]
async fn recovery_reads_history_only_where_there_is_work() {
    let mut h = Harness::new().await;
    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(h.conversation().await);
    }
    let [idle_corrupt, open_call, open_execution, running_task, _idle] =
        <[String; 5]>::try_from(ids).unwrap();
    for id in [&idle_corrupt, &open_call, &running_task] {
        hello(&h, id).await;
    }
    h.insert_command(&open_call, "bash", "x").await;
    let (running, open) = (running_task.clone(), open_execution.clone());
    job(&h, move |unit| {
        let bash = serde_json::from_value(json!({
            "id": "bash", "conversationId": running, "toolCallId": "tool",
            "command": "echo hi", "workingDirectory": "/tmp", "processRef": null,
            "status": "running", "exitCode": null, "startedAt": at(1), "finishedAt": null,
        }))?;
        store::async_bash::insert(unit.db, &bash)?;
        unit.start_execution(&open)?;
        Ok(())
    })
    .await;
    sql(
        &h,
        format!(
            "UPDATE conversation_event SET payload='{{' WHERE conversation_id IN \
             ('{idle_corrupt}', '{open_call}', '{running_task}')"
        ),
    )
    .await;
    h.restart().await;
    assert_eq!(h.history(&open_execution).await, ["started", "interrupted"]);
    let mut expected = [open_call, running_task];
    expected.sort();
    assert_eq!(failed_ids(&h), expected);
}

/// Only a status that covers the last event is trusted.
#[tokio::test]
async fn recovery_updates_a_status_that_is_behind_its_history() {
    let mut h = Harness::new().await;
    let id = h.conversation().await;
    let key = id.clone();
    job(&h, move |unit| {
        unit.start_execution(&key)?;
        Ok(())
    })
    .await;
    sql(
        &h,
        format!("UPDATE conversation SET status='idle', status_event_sequence=0 WHERE id='{id}'"),
    )
    .await;
    h.restart().await;
    assert_eq!(h.history(&id).await, ["started", "interrupted"]);
}

#[tokio::test]
async fn damaged_history_found_after_the_start_is_reported() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    hello(&h, &id).await;
    let key = id.clone();
    job(&h, move |unit| {
        store::conversations::modify(unit.db, &key, |row| {
            row.head_event_id = Some(format!("event-{key}"));
        })?;
        Ok(())
    })
    .await;
    let page = || HistoryPage {
        limit: Some(10),
        ..HistoryPage::default()
    };
    assert_eq!(h.engine.history_page(&id, page()).await.unwrap().len(), 1);
    sql(
        &h,
        format!("UPDATE conversation_event SET payload='{{' WHERE conversation_id='{id}'"),
    )
    .await;
    assert!(h.engine.history_page(&id, page()).await.is_err());
    assert!(h.engine.events_since(&id, 0).await.is_err());
    let read = (id.clone(), "events.read".to_owned());
    assert_eq!(failures(&h), [read.clone(), read]);
}
