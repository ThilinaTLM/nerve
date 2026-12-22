//! `NERVE_GPUI_FIXTURE_FOLDS=<mode>` adds a scripted run of tool calls to the
//! fixture, so tool folds can be checked without a daemon: earlier calls are
//! taken into a fold at the live pace while the run goes on, and the rest
//! drain into it once the run ends. The run repeats every cycle.
//!
//! Modes: `steady` (a call about every 1.4 s), `burst` (eight calls 120 ms
//! apart, then a pause), `slow` (a call every 4 s).

use std::time::Duration;

use chrono::{DateTime, Utc};
use gpui::{App, Entity};
use nerve_client::contracts::{ConversationEvent, ConversationSummaryStatus, ToolCall};
use serde_json::{Value, json};

use crate::conversation::Conversation;

const CONVERSATION: &str = "conv_fixture";

/// Calls per run and what they look like.
const CALLS: [(&str, &str); 8] = [
    (
        "read",
        r#"{"path":"crates/nerve-app/src/transcript/fold.rs"}"#,
    ),
    ("grep", r#"{"pattern":"RowChange::Splice","path":"crates"}"#),
    ("bash", r#"{"command":"cargo test -p nerve-app fold"}"#),
    (
        "edit",
        r#"{"path":"crates/nerve-app/src/transcript/rows.rs","edits":[{"oldText":"calls: Vec<ToolKey>","newText":"members: Vec<Rc<Row>>"}]}"#,
    ),
    (
        "read",
        r#"{"path":"crates/nerve-app/src/views/transcript/fold.rs"}"#,
    ),
    ("ls", r#"{"path":"crates/nerve-app/src/views/transcript"}"#),
    (
        "bash",
        r#"{"command":"cargo clippy --workspace --all-targets"}"#,
    ),
    (
        "write",
        r#"{"path":"notes/folds.md","content":"Folds absorb at the web's pace.\n"}"#,
    ),
];

#[derive(Clone, Copy)]
enum Mode {
    Steady,
    Burst,
    Slow,
}

pub fn apply(thread: &Entity<Conversation>, cx: &mut App) {
    let Ok(mode) = std::env::var("NERVE_GPUI_FIXTURE_FOLDS") else {
        return;
    };
    let mode = match mode.as_str() {
        "burst" => Mode::Burst,
        "slow" => Mode::Slow,
        _ => Mode::Steady,
    };
    let thread = thread.downgrade();
    cx.spawn(async move |cx| {
        let mut run = 0u64;
        let mut head: Option<String> = None;
        let mut sequence = 1_000_000u64;
        loop {
            run += 1;
            let alive = thread.update(cx, |thread, cx| {
                head = thread
                    .transcript
                    .read(cx)
                    .transcript()
                    .head()
                    .map(str::to_string);
                thread.sync_run(Some(ConversationSummaryStatus::Running), cx);
            });
            if alive.is_err() {
                break;
            }
            let mut steps = Script {
                run,
                sequence: &mut sequence,
                head: &mut head,
            }
            .build();
            for (delay, step) in steps.drain(..) {
                cx.background_executor().timer(delay).await;
                let applied = thread.update(cx, |thread, cx| {
                    thread.change_transcript(cx, |t| match step {
                        Step::Event(event) => t.append(*event),
                        Step::State(call) => t.set_tool_state(*call),
                    });
                });
                if applied.is_err() {
                    return;
                }
            }
            let gap = match mode {
                Mode::Burst => 400,
                _ => 900,
            };
            cx.background_executor()
                .timer(Duration::from_millis(gap))
                .await;
            let ended = thread.update(cx, |thread, cx| {
                thread.sync_run(Some(ConversationSummaryStatus::Idle), cx);
            });
            if ended.is_err() {
                break;
            }
            // Room to watch the drain, then the next run.
            cx.background_executor().timer(Duration::from_secs(8)).await;
        }
    })
    .detach();

    /// One scripted run: prompt, calls, closing text.
    struct Script<'a> {
        run: u64,
        sequence: &'a mut u64,
        head: &'a mut Option<String>,
    }

    impl Script<'_> {
        fn next(
            &mut self,
            id: String,
            make: impl FnOnce(&str, u64, Option<&str>) -> Value,
        ) -> ConversationEvent {
            *self.sequence += 1;
            let value = make(&id, *self.sequence, self.head.as_deref());
            *self.head = Some(id);
            serde_json::from_value(value).expect("fixture events match the contract")
        }

        fn build(mut self) -> Vec<(Duration, Step)> {
            let run = self.run;
            let mode = match std::env::var("NERVE_GPUI_FIXTURE_FOLDS").as_deref() {
                Ok("burst") => Mode::Burst,
                Ok("slow") => Mode::Slow,
                _ => Mode::Steady,
            };
            let start = Utc::now();
            // Simulated time of the next step: events carry it as `createdAt`.
            let mut t = 600i64;
            let at = |t: i64| start + chrono::Duration::milliseconds(t);
            let mut steps: Vec<(Duration, Step)> = Vec::new();
            let prompt = self.next(format!("evt_fold_p_{run}"), |id, seq, prev| {
                base(
                    id,
                    seq,
                    prev,
                    None,
                    "user_message",
                    at(t),
                    json!({
                        "text": "Fold the settled calls", "originalText": "Fold the settled calls",
                        "source": "user", "senderConversationId": null,
                    }),
                )
            });
            steps.push((Duration::from_millis(600), Step::Event(Box::new(prompt))));
            for (ix, (tool, args)) in CALLS.iter().enumerate() {
                let turn = format!("turn_fold_{run}_{ix}");
                let call = format!("call_fold_{run}_{ix}");
                let args: Value = serde_json::from_str(args).expect("fixture args");
                let assistant_id = format!("evt_fold_a_{run}_{ix}");
                let mut content = vec![
                    json!({ "type": "toolCall", "id": call, "name": tool, "arguments": args }),
                ];
                if ix % 3 == 1 {
                    content.insert(0, json!({ "type": "thinking", "thinking": "**Checking the callers**\n\nThe splice indices must follow the fold." }));
                }
                let gap = match mode {
                    Mode::Steady => 1100,
                    Mode::Slow => 3600,
                    Mode::Burst => 120,
                };
                t += gap;
                let assistant = self.next(assistant_id.clone(), |id, seq, prev| {
                    base(id, seq, prev, Some(&turn), "assistant_message", at(t), json!({
                        "content": content, "api": "x", "provider": "fixture", "model": "fixture-1",
                        "usage": { "input": 1200, "output": 300, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 1500,
                                   "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
                        "stopReason": "toolUse",
                    }))
                });
                steps.push((
                    Duration::from_millis(gap as u64),
                    Step::Event(Box::new(assistant)),
                ));
                t += 20;
                let started = at(t);
                let state: ToolCall = serde_json::from_value(json!({
                    "arguments": args, "assistantEventId": assistant_id, "contentIndex": content.len() - 1,
                    "conversationId": CONVERSATION, "executionClaim": null, "id": format!("tool_{call}"),
                    "interaction": null, "origin": "model", "providerCallId": call, "state": "running",
                    "supervision": null, "interactionResolution": null, "toolName": tool, "turnId": turn,
                    "updatedAt": started.to_rfc3339(),
                }))
                .expect("tool call");
                steps.push((Duration::from_millis(20), Step::State(Box::new(state))));
                let result = match *tool {
                    "bash" => {
                        json!({ "exitCode": if ix == 6 { 1 } else { 0 }, "content": "test result: ok. 12 passed\n" })
                    }
                    "edit" => {
                        json!({ "text": "Edited", "details": { "diff": "-    calls: Vec<ToolKey>,\n+    members: Vec<Rc<Row>>,\n" } })
                    }
                    _ => json!({ "text": "ok" }),
                };
                let took = if matches!(mode, Mode::Burst) { 60 } else { 350 };
                t += took;
                let response = self.next(format!("evt_fold_r_{run}_{ix}"), |id, seq, prev| {
                    base(id, seq, prev, Some(&turn), "tool_call_response", at(t), json!({
                        "arguments": args, "assetIds": [], "assistantEventId": assistant_id,
                        "contentIndex": content.len() - 1, "origin": "model",
                        "outcome": "completed", "providerCallId": call, "resolutionRequestId": null,
                        "supervision": null, "interactionResolution": null,
                        "toolCallId": format!("tool_{call}"), "toolName": tool,
                        "startedAt": started.to_rfc3339(),
                        "userProjection": { "argsPreview": args, "resultPreview": result },
                    }))
                });
                steps.push((
                    Duration::from_millis(took as u64),
                    Step::Event(Box::new(response)),
                ));
            }
            t += 900;
            let closing = self.next(format!("evt_fold_c_{run}"), |id, seq, prev| {
                base(id, seq, prev, Some(&format!("turn_fold_{run}_end")), "assistant_message", at(t), json!({
                    "content": [{ "type": "text", "text": format!("Run {run} done: the calls above fold as the run goes on.") }],
                    "api": "x", "provider": "fixture", "model": "fixture-1",
                    "usage": { "input": 1200, "output": 300, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 1500,
                               "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
                    "stopReason": "stop",
                }))
            });
            steps.push((Duration::from_millis(900), Step::Event(Box::new(closing))));
            steps
        }
    }
}

enum Step {
    Event(Box<ConversationEvent>),
    State(Box<ToolCall>),
}

fn base(
    id: &str,
    sequence: u64,
    previous: Option<&str>,
    turn: Option<&str>,
    kind: &str,
    now: DateTime<Utc>,
    payload: Value,
) -> Value {
    json!({
        "id": id, "conversationId": CONVERSATION, "sequence": sequence,
        "previousEventId": previous, "turnId": turn, "inputId": null,
        "createdAt": now.to_rfc3339(), "type": kind,
        "llmRepresentation": match kind {
            "user_message" => "user",
            "assistant_message" => "assistant",
            "tool_call_response" => "tool_result",
            _ => "none",
        },
        "payload": payload,
    })
}
