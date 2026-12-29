//! `NERVE_GPUI_FIXTURE_MESSAGES=<mode>` adds the message rows to the fixture
//! transcript: every notice kind, queued prompts and the activity row.
//!
//! Modes (`1` is `activity`):
//! - `activity`: the notices, two queued prompts and a long-running turn.
//! - `retry`: the notices and a retry countdown in the activity row.
//! - `compaction`: a compaction in flight with its draft summary.
//! - `starting`: a queued prompt that is about to start (the normal skin).
//! - `pending`: the turn is over, a sub-agent and a command still run.
//! - `cycle`: a run starts and ends every few seconds, so the activity row
//!   opens and closes over and over (its enter and leave transitions).

use chrono::{DateTime, SecondsFormat, Utc};
use gpui::{App, Entity};
use nerve_client::contracts::{
    AsyncBash, CompactionOperation, ConversationEvent, ConversationSummary,
    ConversationSummaryStatus, QueuedInput,
};
use serde_json::{Value, json};

use crate::conversation::Conversation;

const CONVERSATION: &str = "conv_fixture";
/// How long each phase of the `cycle` mode (running, then idle) lasts.
const CYCLE_PHASE: std::time::Duration = std::time::Duration::from_millis(3500);

/// Appends the message rows to the thread when the mode is set.
pub fn apply(thread: &Entity<Conversation>, cx: &mut App) {
    let Ok(mode) = std::env::var("NERVE_GPUI_FIXTURE_MESSAGES") else {
        return;
    };
    let mode = if mode == "1" {
        "activity".to_string()
    } else {
        mode
    };
    let now = Utc::now();
    thread.update(cx, |thread, cx| {
        let mut head = thread
            .transcript
            .read(cx)
            .transcript()
            .head()
            .map(str::to_string);
        let mut run = String::new();
        let mut events = Vec::new();
        for (n, (seconds_ago, make)) in notice_events(&mode).into_iter().enumerate() {
            let id = format!("evt_msg_{n}");
            let mut value = make(&id, head.as_deref());
            value["createdAt"] = json!(at(now, seconds_ago));
            value["conversationId"] = json!(CONVERSATION);
            // A run's states name its `started` event.
            let payload = &mut value["payload"];
            if payload["transition"] == "started" {
                run = id.clone();
            } else if payload["executionId"] == "@run" {
                payload["executionId"] = json!(run);
            }
            let event: ConversationEvent =
                serde_json::from_value(value).expect("fixture events match the contract");
            head = Some(event_id(&event));
            events.push(event);
        }
        thread.change_transcript(cx, |t| {
            for event in events {
                t.append(event);
            }
        });
        let mut status = None;
        match mode.as_str() {
            "activity" | "retry" => {
                status = Some(ConversationSummaryStatus::Running);
                thread.queue = vec![
                    queued(
                        "in_a",
                        "Also run the formatter once that is done.",
                        1,
                        now,
                        20,
                    ),
                    queued("in_b", "And then summarize what changed.", 2, now, 10),
                ];
            }
            "starting" => {
                thread.queue = vec![queued("in_a", "Check the failing test again.", 1, now, 1)];
            }
            "compaction" => {
                status = Some(ConversationSummaryStatus::Running);
                thread.compaction = Some(operation(now));
            }
            "pending" => {
                thread.children = vec![child("Auth research")];
                thread.async_bash = vec![bash("pnpm test --watch")];
            }
            "cycle" => {
                cx.spawn(async move |this, cx| {
                    let mut running = false;
                    loop {
                        cx.background_executor().timer(CYCLE_PHASE).await;
                        running = !running;
                        let status = running.then_some(ConversationSummaryStatus::Running);
                        if this.update(cx, |t, cx| t.sync_run(status, cx)).is_err() {
                            break;
                        }
                    }
                })
                .detach();
            }
            other => eprintln!("fixture: unknown NERVE_GPUI_FIXTURE_MESSAGES mode {other:?}"),
        }
        thread.sync_run(status, cx);
        // Not in `retry`: output after the retry state ends its countdown.
        if mode == "activity" {
            // A thinking draft, so the activity label has a block to follow.
            let delta = serde_json::from_value(json!({
                "type": "assistant_thinking", "turnId": "turn_live",
                "contentIndex": 0, "delta": "Comparing the two migration plans before editing.",
            }))
            .expect("a live delta");
            thread.change_transcript(cx, |t| t.apply_live(delta));
            thread.sync_run(status, cx);
        }
    });
}

fn at(now: DateTime<Utc>, seconds_ago: i64) -> String {
    (now - chrono::Duration::seconds(seconds_ago)).to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn event_id(event: &ConversationEvent) -> String {
    match event {
        ConversationEvent::UserMessage { id, .. }
        | ConversationEvent::AssistantMessage { id, .. }
        | ConversationEvent::SystemEvent { id, .. }
        | ConversationEvent::Compaction { id, .. }
        | ConversationEvent::ToolCallResponse { id, .. } => id.clone(),
    }
}

type Make = Box<dyn Fn(&str, Option<&str>) -> Value>;

fn base(
    kind: &'static str,
    turn: Option<&'static str>,
    input: Option<&'static str>,
    payload: Value,
) -> Make {
    Box::new(move |id, previous| {
        json!({
            "id": id, "sequence": 90_000, "previousEventId": previous, "turnId": turn,
            "inputId": input, "type": kind,
            "llmRepresentation": match kind {
                "user_message" | "compaction" => "user",
                "assistant_message" => "assistant",
                _ => "none",
            },
            "payload": payload.clone(),
        })
    })
}

fn system(payload: Value) -> Make {
    base("system_event", Some("turn_msg"), None, payload)
}

fn user(text: &str) -> Make {
    base(
        "user_message",
        Some("turn_msg"),
        None,
        json!({ "text": text, "originalText": text, "source": "user", "senderConversationId": null }),
    )
}

fn assistant(text: &str, stop: &str, error: Option<&str>) -> Make {
    base(
        "assistant_message",
        Some("turn_failed"),
        None,
        json!({
            "content": [{ "type": "text", "text": text }], "api": "x", "provider": "fixture", "model": "fixture-1",
            "usage": { "input": 1200, "output": 300, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 1500,
                       "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
            "stopReason": stop, "errorMessage": error,
        }),
    )
}

fn task(outcome: &str, text: &str, task: Value) -> Make {
    system(json!({
        "subtype": "task_result", "producer": "fixture", "outcome": outcome, "text": text,
        "assetIds": [], "task": task,
    }))
}

fn execution(transition: &str, extra: Value) -> Make {
    let mut payload = json!({ "subtype": "execution_state", "transition": transition });
    if transition != "started" {
        payload["executionId"] = json!("@run");
    }
    if let (Some(payload), Some(extra)) = (payload.as_object_mut(), extra.as_object()) {
        payload.extend(extra.clone());
    }
    system(payload)
}

/// The stored events, each with its age in seconds. The last execution of the
/// `activity` and `retry` modes is still running.
fn notice_events(mode: &str) -> Vec<(i64, Make)> {
    let report = "Sub-agent \"auth-research\" (explore) completed.\nFound three call sites that read the token without refreshing it.\n\n- `session.ts`: reads `token` directly\n- `client.ts`: caches it for the process\n- `worker.ts`: copies it into a job\n\nThe fix is one shared accessor.\n[Showing the first 50.0KB of 61.2KB; 11.2KB omitted. Full response: /tmp/reports/auth-research.md]";
    let mut events: Vec<(i64, Make)> = vec![
        (600, user("Run the migration and tell me how it went.")),
        (
            590,
            base(
                "compaction",
                None,
                None,
                json!({
                    "summary": "# Goal\nMigrate the session store.\n\n# Done\n- Read the schema\n- Wrote the migration\n- Ran it on a copy\n\n# Next\n- Verify the rollback path\n- Update the docs\n- Ask about the staging window",
                    "firstKeptEventId": null, "tokensBefore": 162_000,
                    "details": {
                        "reason": "threshold", "tokensAfter": 14_000, "compactedMessages": 212,
                        "policy": { "contextWindow": 200_000, "thresholdTokens": 150_000 },
                        "accounting": { "summaryTokens": 2400, "retainedTokens": 11_600, "retainedMessages": 9,
                                        "retentionBudgetExceeded": false },
                    },
                }),
            ),
        ),
        (
            580,
            system(json!({
                "subtype": "fork", "sourceConversationId": "conv_source", "sourceTitle": "Plan the migration",
                "subagents": [], "text": "Forked from conversation conv_source.",
            })),
        ),
        (
            570,
            task(
                "completed",
                report,
                json!({ "kind": "subagent", "id": "conv_child", "assignmentId": "a1" }),
            ),
        ),
        (
            560,
            task(
                "failed",
                "Sub-agent \"lint-sweep\" (review) failed: provider connection lost\nPartial findings: 3 files checked.",
                json!({ "kind": "subagent", "id": "conv_child2", "assignmentId": "a2" }),
            ),
        ),
        (
            550,
            task(
                "completed",
                "Sub-agent \"auth-research\" (explore) is waiting on 1 background command and accepts follow-ups:\n\"pnpm test --watch\" running 3m\nStill waiting for the watcher.",
                json!({ "kind": "subagent", "id": "conv_child3", "assignmentId": "a3" }),
            ),
        ),
        (
            540,
            task(
                "completed",
                "ok",
                json!({ "kind": "bash", "id": "bash_1", "exitCode": 0 }),
            ),
        ),
        (
            530,
            task(
                "completed",
                "error: cannot find module './schema'\n    at load (index.js:4)\nexit status 1",
                json!({ "kind": "bash", "id": "bash_2", "exitCode": 1 }),
            ),
        ),
        (
            520,
            task(
                "failed",
                "Launch \"web\" failed with exit 1: pnpm dev\n[stdout]\nready on :3000\n[stderr]\nerror: port already in use\nexit 1",
                json!({ "kind": "launch", "id": "run_1", "name": "web", "command": "pnpm dev", "exitCode": 1 }),
            ),
        ),
        (
            510,
            system(
                json!({ "subtype": "notification", "producer": "fixture", "text": "The workspace was switched to the `release` branch." }),
            ),
        ),
        (
            508,
            system(
                json!({ "subtype": "notification", "producer": "background-check-in", "text": "Check whether this background work is still making progress:\n- Command bash_1 \"pnpm test --watch\": running 20m, last output 12m ago\n- Sub-agent \"auth-research\": running 31m, last step 4s ago" }),
            ),
        ),
        (500, execution("started", json!({}))),
        (
            495,
            execution(
                "retrying",
                json!({ "retry": { "attempt": 1, "maxAttempts": 3, "delayMs": 4000, "error": "503 {\"error\":{\"message\":\"Service temporarily unavailable\"}}" } }),
            ),
        ),
        (
            480,
            execution(
                "failed",
                json!({ "failure": { "message": "429 {\"error\":{\"message\":\"Rate limit reached for requests\",\"type\":\"rate_limit\"}}", "category": "rate_limit" },
                        "retry": { "attempt": 3, "maxAttempts": 3, "delayMs": 8000, "exhausted": true, "error": "rate limited" } }),
            ),
        ),
        (470, user("Try again with a smaller batch.")),
        (465, execution("started", json!({}))),
        (460, execution("interrupted", json!({}))),
        (450, user("And once more.")),
        (447, execution("started", json!({}))),
        (
            445,
            assistant(
                "Partial answer before the connection dropped.",
                "error",
                Some("Connection error: fetch failed"),
            ),
        ),
    ];
    match mode {
        "activity" => events.push((125, execution("started", json!({})))),
        "retry" => {
            events.push((125, execution("started", json!({}))));
            events.push((
                2,
                execution(
                    "retrying",
                    json!({ "retry": { "attempt": 2, "maxAttempts": 5, "delayMs": 180_000, "error": "502 bad gateway" } }),
                ),
            ));
        }
        "compaction" => events.push((30, execution("started", json!({})))),
        _ => events.push((20, execution("completed", json!({})))),
    }
    events
}

fn queued(
    input_id: &str,
    text: &str,
    sequence: u64,
    now: DateTime<Utc>,
    seconds_ago: i64,
) -> QueuedInput {
    serde_json::from_value(json!({
        "acceptanceSequence": sequence, "acceptedAt": at(now, seconds_ago), "content": text,
        "conversationId": CONVERSATION, "deliveryTarget": "next_turn", "inputId": input_id,
        "senderConversationId": null, "source": "user", "targetExecutionId": null, "wakeWhenIdle": false,
    }))
    .expect("a queued input")
}

fn operation(now: DateTime<Utc>) -> CompactionOperation {
    serde_json::from_value(json!({
        "attempt": 1, "headEventId": null, "id": "cmp_fixture", "reason": "threshold", "revision": 3,
        "startedAt": at(now, 25), "status": "running",
        "summaryPreview": "# Goal\nMigrate the session store.\n\n# Done\n- Read the schema\n- Wrote the migration\n- Ran it on a copy\n- Verified the rollback path",
    }))
    .expect("a compaction operation")
}

fn child(title: &str) -> ConversationSummary {
    let now = at(Utc::now(), 300);
    // Optional fields are absent, not null.
    serde_json::from_value(json!({
        "childCount": 0, "completedAt": null, "createdAt": now,
        "id": "conv_child", "lastParentPromptAt": null, "lastUserMessageAt": null,
        "parentConversationId": CONVERSATION, "parentToolCallId": null, "paused": false,
        "pendingInput": null, "pendingWork": false,
        "pinnedAt": null, "projectId": "proj", "references": [], "status": "running",
        "statusClearedAt": null, "title": title, "updatedAt": now,
    }))
    .unwrap_or_else(|e| panic!("a conversation summary: {e}"))
}

fn bash(command: &str) -> AsyncBash {
    serde_json::from_value(json!({
        "command": command, "conversationId": CONVERSATION, "exitCode": null, "finishedAt": null,
        "id": "bash_run", "processRef": null, "startedAt": at(Utc::now(), 200), "status": "running",
        "toolCallId": "tool_1", "workingDirectory": "/",
    }))
    .expect("a background command")
}
