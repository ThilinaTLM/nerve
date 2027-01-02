use nerve_client::contracts::{ConversationEvent, QueuedInput};
use serde_json::{Value, json};

use super::*;
use crate::transcript::activity::RunActivityKind;
use crate::transcript::notice::{NoticeActionKind, NoticeKind};
use crate::transcript::{LiveDelta, Transcript};

/// A transcript from events in the order they happened.
fn history(events: Vec<ConversationEvent>, head: Option<String>) -> Transcript {
    Transcript::new(events.into_iter().rev().collect(), head)
}

const T0: i64 = 1_767_225_600_000; // 2026-01-01T00:00:00Z

fn at(seconds: i64) -> String {
    chrono::DateTime::from_timestamp_millis(T0 + seconds * 1000)
        .expect("a time")
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn event(
    id: &str,
    previous: Option<&str>,
    turn: Option<&str>,
    input: Option<&str>,
    kind: &str,
    payload: Value,
    seconds: i64,
) -> ConversationEvent {
    serde_json::from_value(json!({
        "id": id, "conversationId": "conv_1", "sequence": 1, "previousEventId": previous,
        "turnId": turn, "inputId": input, "createdAt": at(seconds), "type": kind,
        "llmRepresentation": match kind {
            "user_message" | "compaction" => "user",
            "assistant_message" => "assistant",
            _ => "none",
        },
        "payload": payload,
    }))
    .expect("valid event")
}

fn user(
    id: &str,
    previous: Option<&str>,
    input: Option<&str>,
    text: &str,
    seconds: i64,
) -> ConversationEvent {
    event(
        id,
        previous,
        Some("turn_0"),
        input,
        "user_message",
        json!({ "text": text, "originalText": text, "source": "user", "senderConversationId": null }),
        seconds,
    )
}

fn system(id: &str, previous: &str, payload: Value, seconds: i64) -> ConversationEvent {
    event(
        id,
        Some(previous),
        Some("turn_1"),
        None,
        "system_event",
        payload,
        seconds,
    )
}

fn assistant(
    id: &str,
    previous: &str,
    text: &str,
    stop: &str,
    error: Option<&str>,
) -> ConversationEvent {
    event(
        id,
        Some(previous),
        Some("turn_1"),
        None,
        "assistant_message",
        json!({
            "content": [{ "type": "text", "text": text }], "api": "x", "provider": "p", "model": "m",
            "usage": { "input": 1, "output": 0, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 0,
                       "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
            "stopReason": stop, "errorMessage": error,
        }),
        5,
    )
}

fn started(id: &str, previous: &str, seconds: i64) -> ConversationEvent {
    system(
        id,
        previous,
        json!({ "subtype": "execution_state", "transition": "started" }),
        seconds,
    )
}

fn queued(input_id: &str, text: &str, sequence: u64, accepted: i64) -> QueuedInput {
    serde_json::from_value(json!({
        "acceptanceSequence": sequence, "acceptedAt": at(accepted), "content": text,
        "conversationId": "conv_1", "deliveryTarget": "next_turn", "inputId": input_id,
        "senderConversationId": null, "source": "user", "targetExecutionId": null,
        "wakeWhenIdle": false,
    }))
    .expect("valid queued input")
}

fn compaction(status: &str, started: i64) -> CompactionOperation {
    let mut value = json!({
        "id": "evt_9", "attempt": 1, "headEventId": null, "reason": "manual", "revision": 1,
        "startedAt": at(started), "status": status, "summaryPreview": "",
    });
    if status == "queued" {
        // Behind the first prompt.
        value["inputSequence"] = json!(2);
    }
    serde_json::from_value(value).expect("valid operation")
}

fn running() -> RunContext {
    RunContext {
        running: true,
        ..RunContext::default()
    }
}

fn kinds(transcript: &Transcript) -> Vec<&RowKind> {
    transcript.rows().iter().map(|row| &row.kind).collect()
}

fn user_of(row: &RowKind) -> (&str, Option<&QueuedState>, Option<&str>) {
    match row {
        RowKind::User {
            text,
            queued,
            event_id,
        } => (text, queued.as_ref(), event_id.as_deref()),
        other => panic!("not a user row: {other:?}"),
    }
}

#[test]
fn queued_prompts_follow_the_rows_and_delivery_keeps_the_row() {
    let mut transcript = history(
        vec![user("evt_1", None, None, "first", 0)],
        Some("evt_1".into()),
    );
    transcript.sync(
        RunContext {
            queue: vec![queued("in_1", "later", 1, 10)],
            ..running()
        },
        T0,
    );
    // The activity row follows the queued prompt.
    assert_eq!(transcript.len(), 3);
    let key = RowKey::Queued {
        input_id: "in_1".into(),
    };
    assert_eq!(transcript.rows()[1].key, key);
    let (text, state, event_id) = user_of(&transcript.rows()[1].kind);
    assert_eq!((text, event_id), ("later", None));
    assert_eq!(state.map(|s| s.input_id.as_str()), Some("in_1"));
    transcript.take_changes();

    // The stored message arrives before the queue notice does.
    let changes = transcript.append(user("evt_2", Some("evt_1"), Some("in_1"), "later", 12));
    assert_eq!(changes, vec![RowChange::Updated(1)]);
    assert_eq!(transcript.rows()[1].key, key);
    let (_, state, event_id) = user_of(&transcript.rows()[1].kind);
    assert_eq!((state, event_id), (None, Some("evt_2")));
    // The stale queue entry does not bring a second row back.
    transcript.sync(
        RunContext {
            queue: vec![queued("in_1", "later", 1, 10)],
            ..running()
        },
        T0,
    );
    assert_eq!(transcript.len(), 3);
}

#[test]
fn only_a_prompt_behind_other_work_wears_the_queued_skin() {
    let mut transcript = history(
        vec![user("evt_1", None, None, "old", 0)],
        Some("evt_1".into()),
    );
    let waiting = |transcript: &Transcript| -> Vec<bool> {
        transcript
            .rows()
            .iter()
            .filter_map(|row| match &row.kind {
                RowKind::User {
                    queued: Some(q), ..
                } => Some(q.waiting),
                _ => None,
            })
            .collect()
    };
    // Idle, first in line: it is about to start.
    transcript.sync(
        RunContext {
            queue: vec![queued("in_1", "a", 1, 10)],
            ..RunContext::default()
        },
        T0,
    );
    assert_eq!(waiting(&transcript), [false]);
    // A second one waits behind it.
    transcript.sync(
        RunContext {
            queue: vec![queued("in_1", "a", 1, 10), queued("in_2", "b", 2, 11)],
            ..RunContext::default()
        },
        T0,
    );
    assert_eq!(waiting(&transcript), [false, true]);
    // A turn that was executing when the prompt was accepted holds it back.
    let mut busy = history(
        vec![
            user("evt_1", None, None, "old", 0),
            started("evt_2", "evt_1", 1),
        ],
        Some("evt_2".into()),
    );
    busy.sync(
        RunContext {
            queue: vec![queued("in_1", "a", 1, 10)],
            ..running()
        },
        T0,
    );
    assert_eq!(waiting(&busy), [true]);
    // ... but not once that execution ended before the acceptance.
    let mut ended = history(
        vec![
            user("evt_1", None, None, "old", 0),
            started("evt_2", "evt_1", 1),
            system(
                "evt_3",
                "evt_2",
                json!({ "subtype": "execution_state", "transition": "completed", "executionId": "evt_2" }),
                2,
            ),
        ],
        Some("evt_3".into()),
    );
    ended.sync(
        RunContext {
            queue: vec![queued("in_1", "a", 1, 10)],
            ..RunContext::default()
        },
        T0,
    );
    assert_eq!(waiting(&ended), [false]);
    // Another input delivered after this one was accepted was ahead of it.
    let mut ahead = history(
        vec![user("evt_1", None, Some("in_0"), "x", 12)],
        Some("evt_1".into()),
    );
    ahead.sync(
        RunContext {
            queue: vec![queued("in_1", "a", 1, 10)],
            ..RunContext::default()
        },
        T0,
    );
    assert_eq!(waiting(&ahead), [true]);
    // A compaction outside a run holds it back.
    for (status, held) in [
        ("running", true),
        ("stopping", true),
        ("failed", false),
        ("completed", false),
    ] {
        transcript.sync(
            RunContext {
                queue: vec![queued("in_1", "a", 1, 10)],
                compaction: Some(compaction(status, 9)),
                ..RunContext::default()
            },
            T0,
        );
        assert_eq!(waiting(&transcript), [held], "{status}");
    }
}

#[test]
fn a_scheduled_compaction_stands_among_the_queued_prompts_in_delivery_order() {
    let mut transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            started("evt_2", "evt_1", 1),
        ],
        Some("evt_2".into()),
    );
    let queue = || vec![queued("in_1", "a", 1, 10), queued("in_2", "b", 2, 12)];
    let mut tail = |status: &str| -> Vec<String> {
        transcript.sync(
            RunContext {
                queue: queue(),
                compaction: Some(compaction(status, 11)),
                ..running()
            },
            T0 + 20_000,
        );
        transcript
            .rows()
            .iter()
            .filter_map(|row| match &row.kind {
                RowKind::User { text, .. } => Some(text.clone()),
                RowKind::Compaction(_) => Some("compaction".to_string()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(tail("queued"), ["go", "a", "compaction", "b"]);
    assert_eq!(tail("running"), ["go", "compaction", "a", "b"]);
    assert_eq!(tail("cancelled"), ["go", "a", "b"]);
    // The card says what it waits for.
    let mut waits_for = |queue: Vec<QueuedInput>| {
        transcript.sync(
            RunContext {
                queue,
                compaction: Some(compaction("queued", 11)),
                ..running()
            },
            T0 + 21_000,
        );
        transcript.rows().iter().find_map(|row| match &row.kind {
            RowKind::Compaction(notice) => notice.summary.clone(),
            _ => None,
        })
    };
    assert_eq!(
        waits_for(queue()).as_deref(),
        Some("Runs after the agent responds to the prompts above.")
    );
    assert_eq!(
        waits_for(vec![queued("in_2", "b", 2, 12)]).as_deref(),
        Some("Runs after the current step.")
    );
}

#[test]
fn a_scheduled_compaction_leaves_the_activity_row_alone() {
    let label = |compaction: Option<CompactionOperation>| {
        let mut transcript = history(
            vec![
                user("evt_1", None, None, "go", 0),
                started("evt_2", "evt_1", 1),
            ],
            Some("evt_2".into()),
        );
        transcript.sync(running(), T0 + 2_000);
        transcript.sync(
            RunContext {
                compaction,
                ..running()
            },
            T0 + 3_000,
        );
        transcript.tick(T0 + 9_000);
        let signature = transcript.activity_source().signature;
        (
            signature,
            activity(&transcript).and_then(|row| row.label.clone()),
        )
    };
    assert_eq!(label(Some(compaction("queued", 3))), label(None));
}

#[test]
fn a_status_notice_replaces_the_failed_attempts_of_its_run() {
    let failed = assistant(
        "evt_3",
        "evt_2",
        "partial",
        "error",
        Some("503 upstream down"),
    );
    let mut transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            started("evt_2", "evt_1", 1),
        ],
        Some("evt_2".into()),
    );
    transcript.append(failed);
    // Without a status of its run, a failed notice stands in front of the text.
    assert_eq!(transcript.len(), 3);
    let RowKind::RunStatus(legacy) = &transcript.rows()[1].kind else {
        panic!("{:?}", transcript.rows()[1])
    };
    assert_eq!(legacy.badge, "run_failed");
    assert_eq!(legacy.error.as_deref(), Some("503 upstream down"));
    assert_eq!(
        legacy.chips.last().map(|c| c.text.as_str()),
        Some("HTTP 503")
    );
    assert!(matches!(transcript.rows()[2].kind, RowKind::Text { .. }));
    transcript.take_changes();

    // The stored retry status says it better: the failed attempt goes.
    let retry = system(
        "evt_4",
        "evt_3",
        json!({
            "subtype": "execution_state", "transition": "retrying", "executionId": "evt_2",
            "retry": { "attempt": 1, "maxAttempts": 3, "delayMs": 4000, "error": "503 upstream down" },
        }),
        6,
    );
    let changes = transcript.append(retry);
    assert_eq!(transcript.len(), 2);
    let RowKind::RunStatus(status) = &transcript.rows()[1].kind else {
        panic!()
    };
    assert_eq!(status.badge, "run_retrying");
    assert_eq!(
        status
            .chips
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        ["UI-only", "retry 1/3", "HTTP 503"]
    );
    // Both removals and the append are reported, in order.
    assert!(
        changes
            .iter()
            .any(|c| matches!(c, RowChange::Splice { count: 0, .. }))
    );
    assert_eq!(transcript.index_of(&transcript.rows()[1].key), Some(1));

    // A failed attempt after the status is hidden at once; the notice is stored first.
    let mut later = history(
        vec![
            user("evt_1", None, None, "go", 0),
            started("evt_2", "evt_1", 1),
            system(
                "evt_3",
                "evt_2",
                json!({ "subtype": "execution_state", "transition": "failed", "executionId": "evt_2", "failure": { "message": "boom" } }),
                2,
            ),
            assistant("evt_4", "evt_3", "late", "error", Some("boom")),
        ],
        Some("evt_4".into()),
    );
    assert_eq!(later.len(), 2);
    assert!(matches!(later.rows()[1].kind, RowKind::RunStatus(_)));
    later.take_changes();
}

#[test]
fn one_legacy_notice_speaks_for_all_the_failed_attempts_of_a_run() {
    let transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            assistant("evt_2", "evt_1", "one", "error", Some("boom")),
            assistant("evt_3", "evt_2", "two", "error", Some("boom")),
        ],
        Some("evt_3".into()),
    );
    let notices = kinds(&transcript)
        .iter()
        .filter(|k| matches!(k, RowKind::RunStatus(_)))
        .count();
    assert_eq!(notices, 1);
    assert_eq!(transcript.len(), 4);
}

#[test]
fn notices_come_from_stored_system_events() {
    let transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            system(
                "evt_2",
                "evt_1",
                json!({ "subtype": "fork", "sourceConversationId": "conv_0", "sourceTitle": "Plan", "subagents": [], "text": "Forked." }),
                1,
            ),
            system(
                "evt_3",
                "evt_2",
                json!({ "subtype": "task_result", "producer": "p", "outcome": "completed", "text": "Sub-agent \"r\" (explore) completed.\nDone", "assetIds": [], "task": { "kind": "subagent", "id": "c", "assignmentId": "a" } }),
                2,
            ),
            system(
                "evt_4",
                "evt_3",
                json!({ "subtype": "task_result", "producer": "p", "outcome": "failed", "text": "web exited\nlog line", "assetIds": [], "task": { "kind": "launch", "id": "run_1", "name": "web", "command": "pnpm dev", "exitCode": 1 } }),
                3,
            ),
            system(
                "evt_5",
                "evt_4",
                json!({ "subtype": "notification", "producer": "agent-profile:x", "text": "hidden" }),
                4,
            ),
            system(
                "evt_6",
                "evt_5",
                json!({ "subtype": "notification", "producer": "tool", "text": "shown" }),
                5,
            ),
            system(
                "evt_7",
                "evt_6",
                json!({ "subtype": "execution_state", "transition": "completed", "executionId": "e" }),
                6,
            ),
        ],
        Some("evt_7".into()),
    );
    let cards: Vec<(&str, NoticeKind)> = transcript
        .rows()
        .iter()
        .skip(1)
        .map(|row| match &row.kind {
            RowKind::System(n) | RowKind::Task(n) => (n.badge.as_str(), n.kind),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        cards,
        [
            ("forked", NoticeKind::Fork),
            ("subagent_completed", NoticeKind::Subagent),
            ("launch_failed", NoticeKind::Launch),
            ("system_event", NoticeKind::System),
        ]
    );
    let RowKind::Task(launch) = &transcript.rows()[3].kind else {
        panic!()
    };
    // The launch's first line restates it; the log follows.
    assert_eq!(
        launch.details.as_ref().map(|d| d.text.as_str()),
        Some("log line")
    );
}

#[test]
fn a_command_notice_learns_its_command_from_the_snapshot() {
    let mut transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            system(
                "evt_2",
                "evt_1",
                json!({ "subtype": "task_result", "producer": "p", "outcome": "completed", "text": "ok", "assetIds": [], "task": { "kind": "bash", "id": "bash_1", "exitCode": 0 } }),
                1,
            ),
        ],
        Some("evt_2".into()),
    );
    let RowKind::Task(before) = &transcript.rows()[1].kind else {
        panic!()
    };
    assert_eq!(before.arg, None);
    assert_eq!(
        before.action.as_ref().map(|a| (&a.kind, a.label.as_str())),
        Some((&NoticeActionKind::OpenTask("bash_1".into()), "Open task"))
    );
    let bash: AsyncBash = serde_json::from_value(json!({
        "command": "pnpm test\n--watch", "conversationId": "conv_1", "exitCode": 0, "finishedAt": null,
        "id": "bash_1", "processRef": null, "startedAt": at(0), "status": "completed",
        "toolCallId": "tool_1", "workingDirectory": "/",
    })).expect("valid bash");
    transcript.take_changes();
    let changes = transcript.sync(
        RunContext {
            async_bash: vec![bash],
            ..RunContext::default()
        },
        T0,
    );
    assert_eq!(changes, vec![RowChange::Updated(1)]);
    let RowKind::Task(after) = &transcript.rows()[1].kind else {
        panic!()
    };
    // A multi-line command goes to its own section; the name stays generic.
    assert_eq!(after.arg.as_deref(), Some("background task"));
    assert_eq!(after.sections[0].label, "Task command");
}

#[test]
fn a_compaction_in_flight_becomes_its_stored_checkpoint_in_place() {
    let mut transcript = history(
        vec![user("evt_1", None, None, "go", 0)],
        Some("evt_1".into()),
    );
    let operation = |status: &str| -> CompactionOperation {
        serde_json::from_value(json!({
            "attempt": 1, "headEventId": "evt_1", "id": "evt_2", "reason": "manual", "revision": 1,
            "startedAt": at(1), "status": status, "summaryPreview": "draft",
        }))
        .expect("valid operation")
    };
    transcript.sync(
        RunContext {
            compaction: Some(operation("running")),
            ..running()
        },
        T0,
    );
    let key = event_key("evt_2", 0);
    assert_eq!(transcript.index_of(&key), Some(1));
    let RowKind::Compaction(card) = &transcript.rows()[1].kind else {
        panic!()
    };
    assert_eq!(card.badge, "compacting");
    transcript.take_changes();

    let stored = event(
        "evt_2",
        Some("evt_1"),
        None,
        None,
        "compaction",
        json!({ "summary": "done", "firstKeptEventId": null, "tokensBefore": 5, "details": null }),
        2,
    );
    let changes = transcript.append(stored);
    assert_eq!(changes, vec![RowChange::Updated(1)]);
    assert_eq!(transcript.index_of(&key), Some(1));
    let RowKind::Compaction(card) = &transcript.rows()[1].kind else {
        panic!()
    };
    assert_eq!(card.badge, "compacted");
    // The completed operation shows nothing further.
    transcript.sync(
        RunContext {
            compaction: Some(operation("completed")),
            ..RunContext::default()
        },
        T0,
    );
    assert_eq!(transcript.len(), 2);
}

fn activity(transcript: &Transcript) -> Option<&RunActivityView> {
    transcript.rows().iter().find_map(|row| match &row.kind {
        RowKind::Activity(view) => Some(view),
        _ => None,
    })
}

use crate::transcript::activity::RunActivityView;

#[test]
fn the_activity_row_follows_the_run_and_wakes_on_its_own_timers() {
    let mut transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            started("evt_2", "evt_1", 0),
        ],
        Some("evt_2".into()),
    );
    assert!(activity(&transcript).is_none());
    transcript.sync(running(), T0 + 10_000);
    // The row is mounted at once but stays closed through the show delay.
    let view = activity(&transcript).expect("a row");
    assert_eq!(
        (view.mounted, view.open, view.label.as_deref()),
        (true, false, None)
    );
    assert_eq!(transcript.activity_wake(T0 + 10_000), Some(T0 + 10_300));
    assert_eq!(
        transcript.rows().last().map(|r| &r.key),
        Some(&RowKey::Activity)
    );
    // The elapsed timer counts from the run's start event.
    assert_eq!(view.elapsed_label(T0 + 10_000).as_deref(), Some("0:10"));

    transcript.tick(T0 + 10_300);
    let view = activity(&transcript).expect("a row");
    assert_eq!(
        (view.open, view.kind, view.label.as_deref()),
        (true, RunActivityKind::Active, Some("Starting…"))
    );

    // Output arrives: a stream is quiet; the row sits after the drafts.
    transcript.apply_live(LiveDelta::AssistantText {
        content_index: 0,
        delta: "hi".into(),
        turn_id: "turn_1".into(),
    });
    // The label is held for its minimum time, then it goes quiet.
    transcript.tick(T0 + 10_400);
    transcript.tick(T0 + 10_700);
    let view = activity(&transcript).expect("a row");
    assert_eq!(view.kind, RunActivityKind::Quiet);
    assert_eq!(transcript.rows().len(), 3);
    assert!(matches!(
        transcript.rows()[1].kind,
        RowKind::Text {
            streaming: true,
            ..
        }
    ));

    // The run ends: a long run says so briefly, then the row goes.
    transcript.append(system(
        "evt_3",
        "evt_2",
        json!({ "subtype": "execution_state", "transition": "completed", "executionId": "evt_2" }),
        12,
    ));
    transcript.sync(RunContext::default(), T0 + 12_000);
    let view = activity(&transcript).expect("a cue");
    assert_eq!(view.label.as_deref(), Some("Done in 0:12"));
    transcript.tick(T0 + 12_000 + 2_500);
    assert!(activity(&transcript).is_none());
}

#[test]
fn a_retrying_run_counts_down_in_the_activity_row() {
    let mut transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            started("evt_2", "evt_1", 0),
            system(
                "evt_3",
                "evt_2",
                json!({
                    "subtype": "execution_state", "transition": "retrying", "executionId": "evt_2",
                    "retry": { "attempt": 2, "maxAttempts": 5, "delayMs": 8000, "error": "boom" },
                }),
                10,
            ),
        ],
        Some("evt_3".into()),
    );
    transcript.sync(running(), T0 + 11_000);
    let view = activity(&transcript).expect("a row");
    assert_eq!(view.kind, RunActivityKind::Retry);
    assert_eq!(
        view.label_at(T0 + 11_000).as_deref(),
        Some("Provider error · retrying in 7s (2/5)")
    );
    assert!((view.countdown_fraction(T0 + 14_000).unwrap() - 0.5).abs() < 1e-6);
    // The status notice stays in the transcript above it.
    assert!(
        transcript
            .rows()
            .iter()
            .any(|r| matches!(&r.kind, RowKind::RunStatus(n) if n.badge == "run_retrying"))
    );

    // The run goes on: the countdown ends with the first output.
    transcript.apply_live(LiveDelta::AssistantText {
        content_index: 0,
        delta: "x".into(),
        turn_id: "turn_2".into(),
    });
    transcript.sync(running(), T0 + 12_000);
    assert_ne!(
        activity(&transcript).expect("a row").kind,
        RunActivityKind::Retry
    );
}

#[test]
fn pending_work_waits_after_the_turn() {
    let bash: AsyncBash = serde_json::from_value(json!({
        "command": "pnpm test --watch --reporter=verbose --coverage --bail --maxWorkers=4 --silent", "conversationId": "conv_1",
        "exitCode": null, "finishedAt": null, "id": "bash_1", "processRef": null, "startedAt": at(0),
        "status": "running", "toolCallId": "tool_1", "workingDirectory": "/",
    })).expect("valid bash");
    let work = pending_work(&[], std::slice::from_ref(&bash));
    assert_eq!(work.len(), 1);
    assert_eq!(work[0].kind, PendingKind::Command);
    let mut transcript = Transcript::default();
    transcript.sync(
        RunContext {
            async_bash: vec![bash],
            ..RunContext::default()
        },
        T0,
    );
    let view = activity(&transcript).expect("waiting row");
    assert_eq!(
        (view.kind, view.pending.len()),
        (RunActivityKind::Waiting, 1)
    );
}

#[test]
fn an_idle_status_before_the_runs_end_event_goes_straight_to_the_done_cue() {
    let mut transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            started("evt_2", "evt_1", 1),
        ],
        Some("evt_2".into()),
    );
    let activity = |transcript: &Transcript| {
        transcript.rows().iter().find_map(|row| match &row.kind {
            RowKind::Activity(view) => Some(view.clone()),
            _ => None,
        })
    };
    let now = T0 + 10_000;
    transcript.sync(running(), now - 5_000);
    transcript.sync(running(), now);
    assert!(activity(&transcript).is_some_and(|v| v.open));

    // The daemon publishes the idle status before the `completed` event: the
    // row stays as it was instead of vanishing.
    transcript.sync(RunContext::default(), now + 10);
    let held = activity(&transcript).expect("the row stays");
    assert!(held.open);
    assert_ne!(held.kind, RunActivityKind::Done);

    // The end event arrives: the completion cue takes over.
    transcript.append(system(
        "evt_3",
        "evt_2",
        json!({ "subtype": "execution_state", "transition": "completed", "executionId": "evt_2" }),
        10,
    ));
    transcript.sync(RunContext::default(), now + 20);
    let done = activity(&transcript).expect("the cue");
    assert_eq!(done.kind, RunActivityKind::Done);
    assert!(done.open);
}

#[test]
fn an_open_execution_in_history_does_not_count_as_running_when_idle() {
    let mut transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            started("evt_2", "evt_1", 1),
        ],
        Some("evt_2".into()),
    );
    transcript.sync(RunContext::default(), T0 + 10_000);
    assert!(
        !transcript
            .rows()
            .iter()
            .any(|row| matches!(row.kind, RowKind::Activity(_)))
    );
}

#[test]
fn compacting_a_rewound_conversation_leaves_no_activity_row() {
    // The head was rewound into a run, so its end event is not on the path.
    let rewound = || {
        history(
            vec![
                user("evt_1", None, None, "go", 0),
                started("evt_2", "evt_1", 1),
            ],
            Some("evt_2".into()),
        )
    };
    let compacting = |status: &str| -> RunContext {
        RunContext {
            running: status == "running",
            compaction: Some(
                serde_json::from_value(json!({
                    "id": "evt_3", "attempt": 1, "headEventId": "evt_2", "reason": "manual",
                    "revision": 1, "startedAt": at(9), "status": status, "summaryPreview": "",
                }))
                .expect("valid operation"),
            ),
            ..RunContext::default()
        }
    };
    // Idle before the compaction, and loaded in the middle of it.
    for idle_first in [true, false] {
        let mut transcript = rewound();
        if idle_first {
            transcript.sync(RunContext::default(), T0 + 5_000);
            // The running status arrives before the compaction starts.
            transcript.sync(running(), T0 + 8_000);
        }
        transcript.sync(compacting("running"), T0 + 9_000);
        let row = activity(&transcript).expect("the compaction row");
        assert_eq!(row.label.as_deref(), Some("Compacting context…"));
        assert_eq!(row.elapsed_label(T0 + 30_000), None);
        transcript.sync(compacting("completed"), T0 + 40_000);
        transcript.tick(T0 + 70_000);
        assert!(activity(&transcript).is_none(), "idle first: {idle_first}");
    }
}

#[test]
fn a_running_call_above_a_finished_one_keeps_the_row_quiet() {
    let call = |id: &str| -> nerve_client::contracts::ToolCall {
        serde_json::from_value(json!({
            "arguments": {}, "assistantEventId": null, "contentIndex": null,
            "conversationId": "conv_1", "executionClaim": null, "id": id, "interaction": null,
            "origin": "model", "providerCallId": id, "state": "running", "supervision": null,
            "interactionResolution": null, "toolName": "bash", "turnId": "turn_1",
            "updatedAt": at(2),
        }))
        .expect("valid call")
    };
    let response = |event_id: &str, previous: &str, id: &str| -> ConversationEvent {
        serde_json::from_value(json!({
            "id": event_id, "conversationId": "conv_1", "sequence": 1, "previousEventId": previous,
            "turnId": "turn_1", "inputId": null, "createdAt": at(3), "type": "tool_call_response",
            "llmRepresentation": "tool_result",
            "payload": {
                "arguments": {}, "assetIds": [], "assistantEventId": null, "contentIndex": null,
                "origin": "model", "outcome": "completed", "providerCallId": id,
                "resolutionRequestId": null, "supervision": null, "interactionResolution": null,
                "toolCallId": id, "toolName": "bash",
                "userProjection": { "argsPreview": "", "resultPreview": { "text": "done" } },
            },
        }))
        .expect("valid response")
    };
    let tool = |id: &str| json!({ "type": "toolCall", "id": id, "name": "bash", "arguments": {} });
    let calls = event(
        "evt_3",
        Some("evt_2"),
        Some("turn_1"),
        None,
        "assistant_message",
        json!({
            "content": [tool("slow"), tool("quick")], "api": "x", "provider": "p", "model": "m",
            "usage": { "input": 1, "output": 0, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 0,
                       "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
            "stopReason": "toolUse",
        }),
        2,
    );
    let mut transcript = history(
        vec![
            user("evt_1", None, None, "go", 0),
            started("evt_2", "evt_1", 1),
        ],
        Some("evt_2".into()),
    );
    transcript.append(calls);
    transcript.set_tool_state(call("slow"));
    transcript.set_tool_state(call("quick"));
    transcript.sync(running(), T0 + 2_000);
    transcript.append(response("evt_4", "evt_3", "quick"));
    transcript.sync(running(), T0 + 3_000);
    transcript.tick(T0 + 60_000);
    let view = activity(&transcript).expect("a row");
    assert_eq!((view.label.as_deref(), view.retry_eligible), (None, false));

    // The long wait counts from when the last call finished.
    transcript.append(response("evt_5", "evt_4", "slow"));
    transcript.sync(running(), T0 + 60_000);
    transcript.tick(T0 + 61_000);
    let view = activity(&transcript).expect("a row");
    assert_eq!(view.label.as_deref(), Some("Reading results…"));
    assert!(!view.retry_eligible);
}

#[test]
fn nothing_to_compact_shows_until_the_user_goes_on() {
    let mut nothing = compaction("failed", 5);
    nothing.nothing_to_compact = Some(true);
    nothing.ended_at = Some(at(6));
    nothing.error_message = Some("Nothing to compact yet.".into());
    let shown = |sent: i64| {
        let mut transcript = history(
            vec![user("evt_1", None, None, "go", sent)],
            Some("evt_1".into()),
        );
        transcript.sync(
            RunContext {
                compaction: Some(nothing.clone()),
                ..RunContext::default()
            },
            T0 + 20_000,
        );
        transcript.rows().iter().find_map(|row| match &row.kind {
            RowKind::Compaction(notice) => Some(notice.clone()),
            _ => None,
        })
    };
    let notice = shown(0).expect("shown");
    assert_eq!(notice.error, None);
    assert_eq!(notice.summary.as_deref(), Some("Nothing to compact yet."));
    assert!(shown(8).is_none());
}
