//! `NERVE_GPUI_FIXTURE_TOOLS=1`: a transcript with every tool kind in every
//! state (completed, failed, denied, cancelled, running with live output,
//! drafting), so tool views can be checked without a daemon. Rows are grouped
//! by state: the settled and running calls come first, the drafts last (they
//! are live blocks, always at the tail).

use nerve_client::contracts::{ConversationEvent, LiveDelta, ToolCall};
use serde_json::{Value, json};

use crate::transcript::Transcript;

const CONVERSATION: &str = "conv_fixture";

#[derive(Clone, Copy, PartialEq)]
enum State {
    Completed,
    Failed,
    Denied,
    Cancelled,
    Running,
    Drafting,
}

impl State {
    const ALL: [State; 6] = [
        State::Completed,
        State::Failed,
        State::Denied,
        State::Cancelled,
        State::Running,
        State::Drafting,
    ];

    fn outcome(self) -> &'static str {
        match self {
            State::Failed => "failed",
            State::Denied => "denied",
            State::Cancelled => "cancelled",
            _ => "completed",
        }
    }
}

/// One tool call's stored shape for the settled states.
struct Sample {
    tool: &'static str,
    args: Value,
    /// The result a completed call stored.
    result: Value,
    /// Live output of the running state: `(stream, chunk)`.
    live: Vec<(&'static str, String)>,
    /// `{ hidden, noun, direction }` of a trimmed preview.
    overflow: Option<Value>,
    /// The supervision record (a quick_script's planned operations).
    supervision: Option<Value>,
}

fn sample(tool: &'static str, args: Value, result: Value) -> Sample {
    Sample {
        tool,
        args,
        result,
        live: Vec::new(),
        overflow: None,
        supervision: None,
    }
}

const RUST_SOURCE: &str = "//! The transcript model.\n\nuse std::collections::HashMap;\n\n/// Identity of a row for its whole life.\n#[derive(Clone, Debug, PartialEq, Eq, Hash)]\npub enum RowKey {\n    Event { event_id: String, index: u32 },\n    Block { turn_id: String, index: u32 },\n    Activity,\n}\n\nimpl RowKey {\n    pub fn id_string(&self) -> String {\n        match self {\n            Self::Event { event_id, index } => format!(\"event:{event_id}:{index}\"),\n            Self::Block { turn_id, index } => format!(\"block:{turn_id}:{index}\"),\n            Self::Activity => \"activity\".to_string(),\n        }\n    }\n}\n";

const TEST_OUTPUT: &str = "\u{1b}[1m\u{1b}[32m   Compiling\u{1b}[0m nerve-app v0.44.1\n\u{1b}[1m\u{1b}[32m    Finished\u{1b}[0m `test` profile [unoptimized + debuginfo] target(s) in 4.21s\n\u{1b}[1m\u{1b}[32m     Running\u{1b}[0m unittests src/main.rs\n\nrunning 12 tests\ntest transcript::keys_are_stable ... \u{1b}[32mok\u{1b}[0m\ntest transcript::tool_progress_buffers ... \u{1b}[32mok\u{1b}[0m\ntest transcript::branches_are_ignored ... \u{1b}[32mok\u{1b}[0m\ntest transcript::thinking_groups ... \u{1b}[32mok\u{1b}[0m\ntest transcript::drafts_replace ... \u{1b}[32mok\u{1b}[0m\ntest transcript::user_origin_keys ... \u{1b}[32mok\u{1b}[0m\ntest transcript::status_transitions ... \u{1b}[32mok\u{1b}[0m\ntest transcript::tail_only ... \u{1b}[32mok\u{1b}[0m\n\ntest result: \u{1b}[32mok\u{1b}[0m. 12 passed; 0 failed; 0 ignored\n";

const EDIT_DIFF: &str = "--- crates/nerve-app/src/transcript/rows.rs\n+++ crates/nerve-app/src/transcript/rows.rs\n@@ -12,3 +12,4 @@\n-    pub fn summary(&self) -> String {\n+    /// A one-line argument summary.\n+    pub fn summary(&self) -> String {\n@@ -40,2 +41,2 @@\n-        old_name()\n+        new_name()\n";

fn samples() -> Vec<Sample> {
    let mut bash = sample(
        "bash",
        json!({ "command": "cargo test -p nerve-app transcript", "timeout": 120 }),
        json!({ "content": TEST_OUTPUT, "exitCode": 0 }),
    );
    bash.live = (0..14)
        .map(|i| {
            (
                "stdout",
                format!("\u{1b}[32m   Compiling\u{1b}[0m crate-{i} v0.1.{i}\n"),
            )
        })
        .collect();

    let grep = sample(
        "grep",
        json!({ "pattern": "RowKey", "path": "crates", "glob": "*.rs" }),
        json!({
            "path": "crates",
            "matches": [
                { "path": "nerve-app/src/transcript/rows.rs", "line": 13, "text": "pub enum RowKey {" },
                { "path": "nerve-app/src/transcript/rows.rs", "line": 48, "text": "impl RowKey {" },
                { "path": "nerve-app/src/transcript/rows.rs", "line": 66, "text": "    pub key: RowKey," },
                { "path": "nerve-app/src/transcript/reducer.rs", "line": 21, "text": "    CompactionState, LiveOutput, PreviewOverflow, Row, RowChange, RowKey, RowKind," },
                { "path": "nerve-app/src/transcript/reducer.rs", "line": 103, "text": "    fn reconcile_tail(&mut self, from: usize, tail: Vec<NewRow>) {" },
                { "path": "nerve-app/src/views/transcript/cache.rs", "line": 9, "text": "pub struct RowCache { entries: HashMap<RowKey, RowState> }" },
                { "path": "nerve-app/src/views/transcript/rows.rs", "line": 17, "text": "    let id = ElementId::Name(row.key.id_string().into());" },
                { "path": "nerve-app/src/views/transcript/mod.rs", "line": 88, "text": "self.cache.retain(|key| rows.contains(key));" },
            ],
            "details": { "totalMatches": 8, "totalFiles": 4 },
        }),
    );

    vec![
        sample(
            "read",
            json!({ "path": "crates/nerve-app/src/transcript/rows.rs", "offset": 1, "limit": 20 }),
            json!({ "content": RUST_SOURCE, "path": "crates/nerve-app/src/transcript/rows.rs" }),
        ),
        bash,
        sample(
            "python_exec",
            json!({ "code": "import json\nrows = [{'id': i} for i in range(3)]\nprint(json.dumps(rows))" }),
            json!({ "content": "[{\"id\": 0}, {\"id\": 1}, {\"id\": 2}]\n", "exitCode": 0,
                    "details": { "durationMs": 42, "inputMode": "inline" } }),
        ),
        sample(
            "edit",
            json!({ "path": "crates/nerve-app/src/transcript/rows.rs", "edits": [
                { "oldText": "    pub fn summary(&self) -> String {", "newText": "    /// A one-line argument summary.\n    pub fn summary(&self) -> String {" },
                { "oldText": "        old_name()", "newText": "        new_name()" } ] }),
            json!({ "details": { "diff": EDIT_DIFF, "operationCount": 2, "appliedCount": 2,
                    "operations": [
                        { "index": 0, "type": "replace_text", "status": "applied" },
                        { "index": 1, "type": "replace_text", "status": "applied" } ] } }),
        ),
        sample(
            "write",
            json!({ "path": "docs/notes.md", "content": "# Notes\n\nThe transcript keeps one row per block.\n\n- rows have stable keys\n- deltas touch only the tail\n- views cache parsed Markdown\n\n## Open questions\n\n1. How do folds absorb?\n2. When do drafts settle?\n" }),
            json!({ "content": "Wrote 214 bytes", "details": { "bytes": 214, "outcome": "created" } }),
        ),
        grep,
        sample(
            "find",
            json!({ "pattern": "*.rs", "path": "crates/nerve-app/src/transcript" }),
            json!({ "path": "crates/nerve-app/src/transcript", "entries": [
                { "path": "activity.rs", "kind": "file" }, { "path": "fold.rs", "kind": "file" },
                { "path": "mod.rs", "kind": "file" }, { "path": "reducer.rs", "kind": "file" },
                { "path": "rows.rs", "kind": "file" }, { "path": "tests/mod.rs", "kind": "file" },
                { "path": "tests/rows.rs", "kind": "file" }, { "path": "tests/fold.rs", "kind": "file" } ] }),
        ),
        sample(
            "ls",
            json!({ "path": "crates/nerve-app/src" }),
            json!({ "path": "crates/nerve-app/src", "entries": [
                { "path": "views", "kind": "directory" }, { "path": "transcript", "kind": "directory" },
                { "path": "markdown", "kind": "directory" }, { "path": "main.rs", "kind": "file" },
                { "path": "store.rs", "kind": "file" }, { "path": "theme.rs", "kind": "file" },
                { "path": "dev", "kind": "directory" }, { "path": "app.rs", "kind": "file" } ] }),
        ),
        sample(
            "web_fetch",
            json!({ "url": "https://example.com/docs/transcript" }),
            json!({ "content": "# Transcript\n\nThe transcript is a list of rows.\n\n- user messages\n- assistant text\n- tool calls\n\nSee [the guide](https://example.com/guide).\n",
                    "details": { "url": "https://example.com/docs/transcript", "status": 200,
                                 "contentType": "text/html", "size": 5120, "converted": true } }),
        ),
        sample(
            "quick_script",
            json!({ "code": "const issue = await jira.issues.get('SCRUM-1');\nreturn issue.summary;" }),
            json!({ "content": "Fix the transcript scroll jump",
                    "details": { "status": "completed", "durationMs": 310, "hostCalls": [
                        { "method": "jira.issues.get", "summary": "SCRUM-1", "outcome": "completed",
                          "durationMs": 120, "targets": ["jira:issue/SCRUM-1"] } ] } }),
        ),
        sample(
            "viewer",
            json!({ "path": "docs/diagram.png", "question": "What does it show?" }),
            json!({ "content": "A flow chart of the transcript data flow.",
                    "details": { "extension": "vision", "tool": "viewer", "sections": [
                        { "id": "explanation", "type": "markdown", "value": "A flow chart of the **transcript** data flow." } ] } }),
        ),
        sample(
            "mystery_tool",
            json!({ "target": "alpha", "api_token": "sk_live_0123456789abcdef0123", "limit": 3 }),
            json!({ "answer": 42, "items": ["a", "b"] }),
        ),
        sample(
            "ask_user",
            json!({ "questions": [{ "id": "q1", "question": "Which branch should I use?",
                    "options": [{ "label": "main" }, { "label": "develop" }] }] }),
            json!({ "questions": [{ "id": "q1", "question": "Which branch should I use?" }] }),
        ),
        sample(
            "subagent_prompt",
            json!({ "assignments": [{ "name": "explorer", "profile": "explore", "prompt": "Find the scroll code." }] }),
            json!({ "content": "explorer (explore): created" }),
        ),
    ]
    .into_iter()
    .chain(super::fixture_scripts::samples().into_iter().map(|s| Sample {
        tool: s.tool,
        args: s.args,
        result: s.result,
        live: s.live,
        overflow: None,
        supervision: s.supervision,
    }))
    .filter(|s| shown(s.tool))
    .collect()
}

/// `NERVE_GPUI_FIXTURE_TOOLS=read,quick_script` limits the showcase to those
/// tools (`1` shows every tool).
fn shown(tool: &str) -> bool {
    match std::env::var("NERVE_GPUI_FIXTURE_TOOLS") {
        Ok(list) if list.contains(|c: char| c.is_ascii_alphabetic()) => {
            list.split(',').any(|name| name.trim() == tool)
        }
        _ => true,
    }
}

/// The result a settled call stores for a state.
fn result_for(sample: &Sample, state: State) -> Value {
    match state {
        State::Failed => json!({ "content": match sample.tool {
            "read" | "write" | "edit" => "ENOENT: no such file or directory, open 'crates/missing.rs'",
            "bash" => "Command timed out after 120s\nstdout:\n   Compiling nerve-app v0.44.1",
            "web_fetch" => "Fetch failed: getaddrinfo ENOTFOUND example.invalid",
            _ => "The tool failed: invalid arguments.",
        } }),
        State::Denied => json!({ "content": "Denied by the user." }),
        State::Cancelled => json!({ "content": "Cancelled before it finished." }),
        _ => sample.result.clone(),
    }
}

// --- events -----------------------------------------------------------------

fn event(value: Value) -> ConversationEvent {
    serde_json::from_value(value).expect("fixture events match the contract")
}

fn base(
    id: &str,
    sequence: u64,
    previous: Option<&str>,
    turn: &str,
    kind: &str,
    payload: Value,
) -> Value {
    json!({
        "id": id, "conversationId": CONVERSATION, "sequence": sequence,
        "previousEventId": previous, "turnId": turn, "inputId": null,
        "createdAt": "2026-12-17T10:00:00.000Z", "type": kind,
        "llmRepresentation": if kind == "assistant_message" { "assistant" } else { "tool_result" },
        "payload": payload,
    })
}

fn assistant(
    id: &str,
    sequence: u64,
    previous: Option<&str>,
    turn: &str,
    call: &str,
    s: &Sample,
) -> ConversationEvent {
    event(base(
        id,
        sequence,
        previous,
        turn,
        "assistant_message",
        json!({
            "content": [{ "type": "toolCall", "id": call, "name": s.tool, "arguments": s.args }],
            "api": "x", "provider": "fixture", "model": "fixture-1",
            "usage": { "input": 1200, "output": 300, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 1500,
                       "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
            "stopReason": "toolUse",
        }),
    ))
}

#[allow(clippy::too_many_arguments)]
fn response(
    id: &str,
    sequence: u64,
    previous: &str,
    turn: &str,
    assistant_id: &str,
    call: &str,
    s: &Sample,
    state: State,
) -> ConversationEvent {
    let mut projection = json!({ "argsPreview": s.args, "resultPreview": result_for(s, state) });
    if let Some(overflow) = &s.overflow {
        projection["previewOverflow"] = overflow.clone();
    }
    event(base(
        id,
        sequence,
        Some(previous),
        turn,
        "tool_call_response",
        json!({
            "arguments": s.args, "assetIds": [], "assistantEventId": assistant_id,
            "contentIndex": 0, "origin": "model", "outcome": state.outcome(),
            "providerCallId": call, "resolutionRequestId": null,
            "supervision": s.supervision, "interactionResolution": null,
            "startedAt": "2026-12-17T10:00:00.000Z",
            "toolCallId": format!("tool_{call}"), "toolName": s.tool,
            "userProjection": projection,
        }),
    ))
}

fn tool_state(call: &str, turn: &str, assistant_id: &str, s: &Sample, state: &str) -> ToolCall {
    serde_json::from_value(json!({
        "arguments": s.args, "assistantEventId": assistant_id, "contentIndex": 0,
        "conversationId": CONVERSATION, "executionClaim": null, "id": format!("tool_{call}"),
        "interaction": null, "origin": "model", "providerCallId": call, "state": state,
        "supervision": s.supervision, "toolName": s.tool, "turnId": turn,
        "updatedAt": "2026-12-17T10:00:01.000Z",
    }))
    .expect("tool call")
}

fn live(value: Value) -> LiveDelta {
    serde_json::from_value(value).expect("live delta")
}

/// The JSON text of a call's arguments, cut part-way (inside a string value
/// where there is a long one).
fn partial_args(args: &Value) -> String {
    let text = args.to_string();
    let cut = text.len() * 3 / 5;
    let mut cut = cut.min(text.len());
    while !text.is_char_boundary(cut) {
        cut += 1;
    }
    text[..cut].to_string()
}

/// Adds the showcase after `head` (the transcript's current head) and returns
/// the new head.
pub fn append(
    transcript: &mut Transcript,
    first_sequence: u64,
    head: Option<String>,
) -> Option<String> {
    let mut sequence = first_sequence;
    let mut previous = head;
    let mut drafts = Vec::new();
    for state in State::ALL {
        for (index, s) in samples().iter().enumerate() {
            let n = format!("{}_{index:02}", state_name(state));
            let (turn, call) = (format!("turn_tools_{n}"), format!("call_tools_{n}"));
            if state == State::Drafting {
                drafts.push((turn, call, s.tool, partial_args(&s.args), index as u64));
                continue;
            }
            let assistant_id = format!("evt_tools_a_{n}");
            let event_a = assistant(
                &assistant_id,
                sequence,
                previous.as_deref(),
                &turn,
                &call,
                s,
            );
            sequence += 1;
            transcript.append(event_a);
            previous = Some(assistant_id.clone());
            if state == State::Running {
                transcript.set_tool_state(tool_state(&call, &turn, &assistant_id, s, "running"));
                for (stream, chunk) in &s.live {
                    transcript.apply_live(live(json!({
                        "type": "tool_progress", "toolCallId": format!("tool_{call}"),
                        "update": { "chunk": chunk, "stream": stream },
                    })));
                }
                continue;
            }
            let response_id = format!("evt_tools_r_{n}");
            let event_r = response(
                &response_id,
                sequence,
                &assistant_id,
                &turn,
                &assistant_id,
                &call,
                s,
                state,
            );
            sequence += 1;
            transcript.append(event_r);
            previous = Some(response_id);
        }
    }
    // Drafts: one live turn per call, the arguments cut part-way.
    for (turn, call, tool, text, index) in drafts {
        transcript.apply_live(live(json!({
            "type": "tool_call_arguments", "turnId": turn, "contentIndex": index, "name": tool,
            "providerCallId": call, "partialArgsText": text,
        })));
    }
    transcript.take_changes();
    previous
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Completed => "completed",
        State::Failed => "failed",
        State::Denied => "denied",
        State::Cancelled => "cancelled",
        State::Running => "running",
        State::Drafting => "drafting",
    }
}

#[cfg(test)]
#[path = "tests/fixture_tools.rs"]
mod tests;
