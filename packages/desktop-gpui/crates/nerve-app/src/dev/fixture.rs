//! `NERVE_GPUI_FIXTURE=<rows>` opens a generated mixed transcript without a
//! daemon. `NERVE_GPUI_FIXTURE_STREAM=1` then simulates a run on top of it:
//! about 60 characters per second of text, streamed tool arguments and bursts
//! of tool output.

use std::collections::VecDeque;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, WindowOptions, div, px, rems, size,
};
use nerve_client::contracts::{ConversationEvent, LiveDelta, ToolCall};
use nerve_ui::prelude::*;
use nerve_ui::style::CONTENT_INSET;
use nerve_ui::{Theme, ThemeId};
use serde_json::{Value, json};

use super::frame_stats::StatsRoot;
use crate::store::Thread;
use crate::transcript::Transcript;
use crate::views::composer::{island_frame, latest_segment};
use crate::views::transcript::{LatestLink, TranscriptView};

const CONVERSATION: &str = "conv_fixture";

/// The fixture's settings from the environment.
pub struct Fixture {
    /// Rows to generate (at least).
    pub rows: usize,
    /// Simulate a run on top of the generated rows.
    pub stream: bool,
}

impl Fixture {
    pub fn from_env() -> Option<Self> {
        let rows = std::env::var("NERVE_GPUI_FIXTURE").ok()?.parse().ok()?;
        Some(Self {
            rows,
            stream: std::env::var_os("NERVE_GPUI_FIXTURE_STREAM").is_some_and(|v| v != "0"),
        })
    }
}

/// Opens the fixture window and returns; the app keeps running.
pub fn open(fixture: Fixture, theme: Option<ThemeId>, window_size: (f32, f32), cx: &mut App) {
    cx.set_global(Theme::new(theme.unwrap_or(ThemeId::NerveDark)));
    nerve_ui::text_area::bind_keys(cx);
    nerve_ui::prelude::bind_modal_keys(cx);
    // Tab, Shift+Tab and Escape as in the workspace, for keyboard checks.
    crate::actions::bind_keys(cx);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Nerve".into()),
                ..Default::default()
            }),
            app_id: Some(crate::desktop_identity::APP_ID.into()),
            ..Default::default()
        },
        move |window, cx| {
            let started = std::time::Instant::now();
            let history = generate(fixture.rows);
            let head = history.last().map(event_id);
            let mut transcript = Transcript::new(Vec::new(), None);
            for event in &history {
                transcript.append(event.clone());
            }
            transcript.take_changes();
            // NERVE_GPUI_FIXTURE_TOOLS=1: every tool kind in every state.
            if std::env::var_os("NERVE_GPUI_FIXTURE_TOOLS").is_some_and(|v| v != "0") {
                super::fixture_tools::append(
                    &mut transcript,
                    history.len() as u64 + 1,
                    head.clone(),
                );
                crate::views::transcript::ExtensionTools::install(
                    &super::fixture_scripts::tool_list(),
                    cx,
                );
            }
            eprintln!(
                "fixture: {} rows from {} events in {:.1} ms",
                transcript.len(),
                history.len(),
                started.elapsed().as_secs_f64() * 1000.
            );
            let thread = cx.new(|_| Thread::loaded(CONVERSATION.into(), transcript));
            super::fixture_messages::apply(&thread, cx);
            super::fixture_folds::apply(&thread, cx);
            let view = cx.new(|cx| TranscriptView::new(thread.clone(), window, cx));
            if fixture.stream {
                let simulation = Simulation::new(history.len() as u64 + 1, head);
                spawn_simulation(thread, simulation, cx);
            }
            let root = cx.new(|cx| FixtureRoot::new(view, cx));
            cx.new(|cx| StatsRoot::new(root, cx))
        },
    )
    .detach_and_log_err(cx);
    cx.activate(true);
}

/// The transcript, with the composer's activity island below it so "Jump
/// to latest" can be checked without a daemon.
struct FixtureRoot {
    view: Entity<TranscriptView>,
    latest: Entity<LatestLink>,
    latest_mounted: bool,
    _observe: Subscription,
}

impl FixtureRoot {
    fn new(view: Entity<TranscriptView>, cx: &mut Context<Self>) -> Self {
        let latest = view.read(cx).latest();
        let observe = cx.observe(&latest, |_, _, cx| cx.notify());
        Self {
            view,
            latest,
            latest_mounted: false,
            _observe: observe,
        }
    }
}

impl Render for FixtureRoot {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.latest.read(cx).shown();
        self.latest_mounted |= shown;
        let exited = cx.weak_entity();
        let island = self.latest_mounted.then(|| {
            island_frame(cx).child(latest_segment(&self.latest, shown, move |_, cx| {
                exited
                    .update(cx, |this, cx| {
                        this.latest_mounted = false;
                        cx.notify();
                    })
                    .ok();
            }))
        });
        v_flex()
            .key_context("Workspace")
            .on_action(|_: &crate::actions::FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &crate::actions::FocusPrevious, window, cx| window.focus_prev(cx))
            .size_full()
            .bg(cx.theme().colors.surface.editor)
            .child(div().flex_1().min_h_0().child(self.view.clone()))
            .child(
                h_flex()
                    .flex_none()
                    .h(rems(2.5))
                    .px(CONTENT_INSET)
                    .justify_end()
                    .children(island),
            )
    }
}

fn spawn_simulation(thread: Entity<Thread>, mut simulation: Simulation, cx: &mut App) {
    let thread = thread.downgrade();
    cx.spawn(async move |cx| {
        loop {
            let step = simulation.next();
            cx.background_executor().timer(step.delay).await;
            let applied = thread.update(cx, |thread, cx| {
                match step.action {
                    Action::Live(delta) => {
                        thread.transcript.apply_live(delta);
                    }
                    Action::Event(event) => {
                        thread.transcript.append(*event);
                    }
                    Action::ToolState(call) => {
                        thread.transcript.set_tool_state(*call);
                    }
                }
                cx.notify();
            });
            if applied.is_err() {
                break;
            }
        }
    })
    .detach();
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

// --- generated transcript -------------------------------------------------

fn event(value: Value) -> ConversationEvent {
    serde_json::from_value(value).expect("fixture events match the contract")
}

fn base(
    id: &str,
    sequence: u64,
    previous: Option<&str>,
    turn: Option<&str>,
    kind: &str,
    payload: Value,
) -> Value {
    json!({
        "id": id, "conversationId": CONVERSATION, "sequence": sequence,
        "previousEventId": previous, "turnId": turn, "inputId": null,
        "createdAt": "2026-12-17T10:00:00.000Z", "type": kind,
        "llmRepresentation": match kind {
            "user_message" => "user",
            "assistant_message" => "assistant",
            "tool_call_response" => "tool_result",
            _ => "none",
        },
        "payload": payload,
    })
}

fn user_event(id: &str, sequence: u64, previous: Option<&str>, text: &str) -> ConversationEvent {
    event(base(
        id,
        sequence,
        previous,
        None,
        "user_message",
        json!({ "text": text, "originalText": text, "source": "user", "senderConversationId": null }),
    ))
}

fn assistant_event(
    id: &str,
    sequence: u64,
    previous: &str,
    turn: &str,
    content: Value,
    stop_reason: &str,
) -> ConversationEvent {
    event(base(
        id,
        sequence,
        Some(previous),
        Some(turn),
        "assistant_message",
        json!({
            "content": content, "api": "x", "provider": "fixture", "model": "fixture-1",
            "usage": { "input": 1200, "output": 300, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 1500,
                       "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
            "stopReason": stop_reason,
        }),
    ))
}

#[allow(clippy::too_many_arguments)]
fn response_event(
    id: &str,
    sequence: u64,
    previous: &str,
    turn: &str,
    assistant: &str,
    content_index: u64,
    call_id: &str,
    tool_name: &str,
    arguments: Value,
    preview: &str,
    result: &str,
) -> ConversationEvent {
    event(base(
        id,
        sequence,
        Some(previous),
        Some(turn),
        "tool_call_response",
        json!({
            "arguments": arguments, "assetIds": [], "assistantEventId": assistant,
            "contentIndex": content_index, "origin": "model", "outcome": "completed",
            "providerCallId": call_id, "resolutionRequestId": null, "supervision": null, "interactionResolution": null,
            "toolCallId": format!("tool_{call_id}"), "toolName": tool_name,
            "userProjection": {
                "argsPreview": preview, "resultPreview": { "text": result },
            },
        }),
    ))
}

const THINKING: &str = "The user wants this checked, so I should read the relevant files first, compare them with what the tests expect and only then change anything. A small, focused edit is better than a rewrite.";

fn markdown_reply(n: u64) -> String {
    format!(
        "Here is what I found for item {n}.\n\n\
         ## Summary\n\n\
         The change touches **three files** and keeps the public API intact:\n\n\
         - `reducer.rs` applies events incrementally\n\
         - `rows.rs` defines the row model\n\
         - the view splices only the rows that changed\n\n\
         ```rust\nfn apply(rows: &mut Vec<Row>, change: RowChange) {{\n    match change {{\n        RowChange::Updated(ix) => rows[ix].version += 1,\n        RowChange::Splice {{ range, count }} => {{ let _ = (range, count); }}\n    }}\n}}\n```\n\n\
         > Measured heights are kept per row, so scrolling stays stable.\n\n\
         See [the notes](https://example.com/notes/{n}) for more."
    )
}

const BASH_OUTPUT: &str = "running 12 tests\ntest transcript::keys_are_stable ... ok\ntest transcript::tool_progress_buffers ... ok\ntest result: ok. 12 passed; 0 failed";

/// Rows one generated turn adds: prompt, thinking, text, bash, text, read, text.
const ROWS_PER_CYCLE: usize = 7;

/// A transcript of at least `rows` rows: user prompts, thinking, Markdown with
/// code, and tool calls with output.
pub fn generate(rows: usize) -> Vec<ConversationEvent> {
    let mut events = Vec::new();
    let mut sequence = 0;
    let mut previous: Option<String> = None;
    let mut push =
        |events: &mut Vec<ConversationEvent>,
         make: &dyn Fn(&str, u64, Option<&str>) -> ConversationEvent| {
            sequence += 1;
            let id = format!("evt_{sequence:06}");
            let e = make(&id, sequence, previous.as_deref());
            previous = Some(event_id(&e));
            events.push(e);
        };
    let mut cycle = 0u64;
    while (cycle as usize) * ROWS_PER_CYCLE < rows {
        cycle += 1;
        let turn_a = format!("turn_{cycle}_a");
        let turn_b = format!("turn_{cycle}_b");
        let turn_c = format!("turn_{cycle}_c");
        let call_a = format!("call_{cycle}_a");
        let call_b = format!("call_{cycle}_b");
        let command = format!("cargo test -p nerve-app transcript_{cycle}");
        push(&mut events, &|id, seq, prev| {
            user_event(
                id,
                seq,
                prev,
                &format!("Please look into item {cycle} and run the tests."),
            )
        });
        let assistant_a = format!("evt_a_{cycle}");
        let content_a = json!([
            { "type": "thinking", "thinking": THINKING },
            { "type": "text", "text": markdown_reply(cycle) },
            { "type": "toolCall", "id": call_a, "name": "bash", "arguments": { "command": command } },
        ]);
        push(&mut events, &|_, seq, prev| {
            assistant_event(
                &assistant_a,
                seq,
                prev.unwrap(),
                &turn_a,
                content_a.clone(),
                "toolUse",
            )
        });
        push(&mut events, &|id, seq, prev| {
            response_event(
                id,
                seq,
                prev.unwrap(),
                &turn_a,
                &assistant_a,
                2,
                &call_a,
                "bash",
                json!({ "command": command }),
                &command,
                BASH_OUTPUT,
            )
        });
        let assistant_b = format!("evt_b_{cycle}");
        let content_b = json!([
            { "type": "text", "text": format!("The tests pass. Let me also read the module for item {cycle}.") },
            { "type": "toolCall", "id": call_b, "name": "read", "arguments": { "path": "crates/nerve-app/src/transcript/mod.rs" } },
        ]);
        push(&mut events, &|_, seq, prev| {
            assistant_event(
                &assistant_b,
                seq,
                prev.unwrap(),
                &turn_b,
                content_b.clone(),
                "toolUse",
            )
        });
        push(&mut events, &|id, seq, prev| {
            response_event(
                id,
                seq,
                prev.unwrap(),
                &turn_b,
                &assistant_b,
                1,
                &call_b,
                "read",
                json!({ "path": "crates/nerve-app/src/transcript/mod.rs" }),
                "crates/nerve-app/src/transcript/mod.rs",
                "//! The conversation transcript model",
            )
        });
        let assistant_c = format!("evt_c_{cycle}");
        let content_c = json!([{ "type": "text", "text": format!("All good for item {cycle}: the model is incremental and the tests cover it.") }]);
        push(&mut events, &|_, seq, prev| {
            assistant_event(
                &assistant_c,
                seq,
                prev.unwrap(),
                &turn_c,
                content_c.clone(),
                "stop",
            )
        });
    }
    events
}

// --- simulated run ----------------------------------------------------------

/// Characters per second of streamed text.
const TEXT_RATE: f64 = 60.;
/// Characters per streamed text delta.
const TEXT_CHUNK: usize = 3;

enum Action {
    Live(LiveDelta),
    Event(Box<ConversationEvent>),
    ToolState(Box<ToolCall>),
}

struct Step {
    delay: Duration,
    action: Action,
}

/// An endless run: prompt, thinking, text, a tool call with streamed
/// arguments and output bursts, its response, then a closing message.
struct Simulation {
    sequence: u64,
    head: Option<String>,
    cycle: u64,
    queue: VecDeque<Step>,
}

impl Simulation {
    fn new(next_sequence: u64, head: Option<String>) -> Self {
        Self {
            sequence: next_sequence - 1,
            head,
            cycle: 0,
            queue: VecDeque::new(),
        }
    }

    fn next(&mut self) -> Step {
        if self.queue.is_empty() {
            self.script_cycle();
        }
        self.queue.pop_front().expect("a script has steps")
    }

    /// An event with `id` that follows the previous one.
    fn chained(
        &mut self,
        id: String,
        make: impl FnOnce(&str, u64, &str) -> ConversationEvent,
    ) -> ConversationEvent {
        self.sequence += 1;
        let e = make(&id, self.sequence, self.head.as_deref().unwrap_or_default());
        self.head = Some(event_id(&e));
        e
    }

    fn push(&mut self, delay_ms: u64, action: Action) {
        self.queue.push_back(Step {
            delay: Duration::from_millis(delay_ms),
            action,
        });
    }

    fn stream_text(&mut self, turn: &str, index: u64, text: &str, thinking: bool) {
        let delay = (TEXT_CHUNK as f64 / TEXT_RATE * 1000.) as u64;
        let chars: Vec<char> = text.chars().collect();
        for chunk in chars.chunks(TEXT_CHUNK) {
            let delta: String = chunk.iter().collect();
            let live = if thinking {
                json!({ "type": "assistant_thinking", "turnId": turn, "contentIndex": index, "delta": delta })
            } else {
                json!({ "type": "assistant_text", "turnId": turn, "contentIndex": index, "delta": delta })
            };
            self.push(
                delay,
                Action::Live(serde_json::from_value(live).expect("live delta")),
            );
        }
    }

    fn script_cycle(&mut self) {
        self.cycle += 1;
        let c = self.cycle;
        let (turn_a, turn_b) = (format!("turn_sim_{c}_a"), format!("turn_sim_{c}_b"));
        let call = format!("call_sim_{c}");
        let command = format!("cargo test -p nerve-app simulated_{c}");
        let reply = markdown_reply(1000 + c);

        let prompt = self.chained(format!("evt_sim_p_{c}"), |id, seq, prev| {
            user_event(
                id,
                seq,
                Some(prev).filter(|p| !p.is_empty()),
                &format!("Simulated prompt {c}"),
            )
        });
        self.push(1200, Action::Event(Box::new(prompt)));
        self.stream_text(&turn_a, 0, THINKING, true);
        self.stream_text(&turn_a, 1, &reply, false);
        // Tool arguments arrive as the growing JSON text.
        let args = format!("{{\"command\":\"{command}\"}}");
        let args_chars: Vec<char> = args.chars().collect();
        for end in (6..=args_chars.len()).step_by(6).chain([args_chars.len()]) {
            let partial: String = args_chars[..end].iter().collect();
            let live = json!({
                "type": "tool_call_arguments", "turnId": turn_a, "contentIndex": 2, "name": "bash",
                "providerCallId": call, "partialArgsText": partial,
            });
            self.push(
                100,
                Action::Live(serde_json::from_value(live).expect("live delta")),
            );
        }
        let assistant_id = format!("evt_sim_a_{c}");
        let content = json!([
            { "type": "thinking", "thinking": THINKING },
            { "type": "text", "text": reply },
            { "type": "toolCall", "id": call, "name": "bash", "arguments": { "command": command } },
        ]);
        let assistant = self.chained(assistant_id.clone(), |_, seq, prev| {
            assistant_event(&assistant_id, seq, prev, &turn_a, content, "toolUse")
        });
        self.push(150, Action::Event(Box::new(assistant)));
        let running = json!({
            "arguments": { "command": command }, "assistantEventId": assistant_id, "contentIndex": 2,
            "conversationId": CONVERSATION, "executionClaim": null, "id": format!("tool_{call}"),
            "interaction": null, "origin": "model", "providerCallId": call, "state": "running",
            "supervision": null, "interactionResolution": null, "toolName": "bash", "turnId": turn_a, "updatedAt": "2026-12-17T10:00:01.000Z",
        });
        self.push(
            30,
            Action::ToolState(Box::new(
                serde_json::from_value(running).expect("tool call"),
            )),
        );
        for burst in 0..4 {
            for line in 0..8 {
                let chunk = format!(
                    "burst {burst} line {line}: compiling nerve-app (simulated output) ........\n"
                );
                let live = json!({ "type": "tool_progress", "toolCallId": format!("tool_{call}"), "update": { "chunk": chunk, "stream": "stdout" } });
                self.push(
                    if line == 0 { 350 } else { 5 },
                    Action::Live(serde_json::from_value(live).expect("live delta")),
                );
            }
        }
        let response = self.chained(format!("evt_sim_r_{c}"), |id, seq, prev| {
            response_event(
                id,
                seq,
                prev,
                &turn_a,
                &assistant_id,
                2,
                &call,
                "bash",
                json!({ "command": command }),
                &command,
                BASH_OUTPUT,
            )
        });
        self.push(300, Action::Event(Box::new(response)));
        let closing = format!(
            "Simulated closing message for run {c}: the output above came from the fixture."
        );
        self.stream_text(&turn_b, 0, &closing, false);
        let content = json!([{ "type": "text", "text": closing }]);
        let id = format!("evt_sim_b_{c}");
        let assistant = self.chained(id.clone(), |_, seq, prev| {
            assistant_event(&id, seq, prev, &turn_b, content, "stop")
        });
        self.push(150, Action::Event(Box::new(assistant)));
    }
}

#[cfg(test)]
#[path = "tests/fixture.rs"]
mod tests;
