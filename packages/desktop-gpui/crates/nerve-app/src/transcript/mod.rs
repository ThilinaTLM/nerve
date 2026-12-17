//! The conversation transcript model: stored events on the head path plus live
//! drafts, reduced incrementally into rows. Pure data, no GPUI.
//!
//! Appending an event or applying a live delta updates only the rows it
//! touches and reports them as [`RowChange`]s; the view applies those to its
//! list instead of diffing the whole conversation.

mod activity;
mod fold;
mod reducer;
pub mod rows;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use nerve_client::contracts::{
    ConversationEvent, ConversationEventToolCallResponsePayloadOutcome as Outcome, LiveDelta,
    ToolCall, ToolCallInteraction, ToolCallState,
};
use serde_json::Value;

pub use rows::{LiveOutput, Row, RowChange, RowKey, ToolKey, ToolRow, ToolStatus};

/// The context a conversation's latest response used.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextTokens {
    pub tokens: u64,
    pub provider: String,
    pub model_id: String,
}

/// A live block that the stored assistant message has not replaced yet.
#[derive(Clone, Debug, PartialEq)]
enum Draft {
    Text(String),
    Thinking(String),
    Tool {
        provider_call_id: String,
        name: String,
        args: String,
    },
}

/// What the daemon says about a call that is not in its row (yet).
#[derive(Default)]
struct ToolData {
    record_id: Option<String>,
    state: Option<ToolCallState>,
    interaction: Option<ToolCallInteraction>,
    live: LiveOutput,
}

static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

/// The head path as rows: stored rows first, then the drafts of the live turn.
pub struct Transcript {
    /// Distinguishes one loaded transcript from the next, so a view knows when
    /// the rows were replaced wholesale rather than changed.
    epoch: u64,
    rows: Vec<Rc<Row>>,
    index: HashMap<RowKey, usize>,
    /// Rows before this index are stored; the rest are drafts.
    stored_len: usize,
    /// Source of row versions.
    clock: u64,
    head: Option<String>,
    context: Option<ContextTokens>,
    /// Live blocks keyed by (turn, content index).
    drafts: BTreeMap<(String, u64), Draft>,
    /// Turns whose stored message has arrived; late deltas for them are ignored.
    settled_turns: HashSet<String>,
    tools: HashMap<ToolKey, ToolData>,
    /// Daemon tool call id → row key, filled from tool states and responses.
    record_ids: HashMap<String, ToolKey>,
    /// Live output of calls whose id is not mapped yet.
    pending_live: HashMap<String, LiveOutput>,
    /// Changes the view has not taken yet.
    pending: Vec<RowChange>,
    /// Every pending change came from a live delta.
    pending_live_only: bool,
    pub activity: Option<String>,
}

impl Default for Transcript {
    fn default() -> Self {
        Self {
            epoch: NEXT_EPOCH.fetch_add(1, Ordering::Relaxed),
            rows: Vec::new(),
            index: HashMap::new(),
            stored_len: 0,
            clock: 0,
            head: None,
            context: None,
            drafts: BTreeMap::new(),
            settled_turns: HashSet::new(),
            tools: HashMap::new(),
            record_ids: HashMap::new(),
            pending_live: HashMap::new(),
            pending: Vec::new(),
            pending_live_only: true,
            activity: None,
        }
    }
}

impl Transcript {
    /// `history` is newest first, as `conversation.getHistory` returns it.
    pub fn new(history: Vec<ConversationEvent>, head: Option<String>) -> Self {
        let mut transcript = Self::default();
        for event in history.into_iter().rev() {
            transcript.ingest(event, false);
        }
        transcript.head = head;
        transcript.pending.clear();
        transcript
    }

    pub fn head(&self) -> Option<&str> {
        self.head.as_deref()
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn rows(&self) -> &[Rc<Row>] {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn row(&self, ix: usize) -> Option<Rc<Row>> {
        self.rows.get(ix).cloned()
    }

    pub fn index_of(&self, key: &RowKey) -> Option<usize> {
        self.index.get(key).copied()
    }

    /// Prompt tokens of the latest response (input plus cache reads and
    /// writes) and the model that produced it: the context in use. `None`
    /// before any response or right after a compaction, until the next one.
    pub fn context_tokens(&self) -> Option<ContextTokens> {
        self.context.clone()
    }

    /// Appends a stored event when it extends the head path. Events on
    /// another branch (and duplicates) change nothing and report no changes.
    pub fn append(&mut self, event: ConversationEvent) -> Vec<RowChange> {
        let (id, previous) = reducer::position(&event);
        if previous.as_deref() != self.head.as_deref() {
            return Vec::new();
        }
        self.pending_live_only = false;
        let start = self.pending.len();
        self.ingest(event, true);
        self.head = Some(id);
        self.pending[start..].to_vec()
    }

    /// Applies a live delta. Only the draft rows at the tail change, except
    /// for tool output, which updates its call's row.
    pub fn apply_live(&mut self, delta: LiveDelta) -> Vec<RowChange> {
        let start = self.pending.len();
        self.live(delta);
        self.pending[start..].to_vec()
    }

    /// Records a call's state and interaction from the snapshot or a notice.
    pub fn set_tool_state(&mut self, call: ToolCall) -> Vec<RowChange> {
        self.pending_live_only = false;
        let start = self.pending.len();
        self.tool_state(call);
        self.pending[start..].to_vec()
    }

    pub fn remove_tool_state(&mut self, tool_call_id: &str) -> Vec<RowChange> {
        self.pending_live_only = false;
        let start = self.pending.len();
        self.clear_tool_state(tool_call_id);
        self.pending[start..].to_vec()
    }

    /// Clears live state (on a terminal execution state or a reconnect).
    pub fn clear_live(&mut self) -> Vec<RowChange> {
        self.pending_live_only = false;
        let start = self.pending.len();
        self.drafts.clear();
        self.activity = None;
        self.pending_live.clear();
        self.reconcile_drafts();
        self.pending[start..].to_vec()
    }

    /// Takes the changes the view has not applied yet, and whether all of
    /// them came from live deltas (which the view may batch per frame).
    pub fn take_changes(&mut self) -> (Vec<RowChange>, bool) {
        let live_only = std::mem::replace(&mut self.pending_live_only, true);
        (std::mem::take(&mut self.pending), live_only)
    }
}

impl ToolRow {
    /// A one-line argument summary for compact views.
    pub fn summary(&self) -> String {
        match &self.partial_args {
            Some(text) => summarize_partial_args(text),
            None => preview_text(&self.args_preview)
                .unwrap_or_else(|| summarize_arguments(&self.arguments)),
        }
    }
}

fn outcome_status(outcome: Outcome) -> ToolStatus {
    match outcome {
        Outcome::Completed => ToolStatus::Completed,
        Outcome::Failed | Outcome::Indeterminate => ToolStatus::Failed,
        Outcome::Denied => ToolStatus::Denied,
        Outcome::Cancelled => ToolStatus::Cancelled,
    }
}

fn state_status(state: &ToolCallState) -> ToolStatus {
    match state {
        ToolCallState::Supervising | ToolCallState::Ready => ToolStatus::Pending,
        ToolCallState::AwaitingApproval => ToolStatus::AwaitingApproval,
        ToolCallState::AwaitingInput => ToolStatus::AwaitingInput,
        ToolCallState::Running => ToolStatus::Running,
    }
}

fn preview_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.trim().is_empty() => Some(one_line(s)),
        _ => None,
    }
}

/// A one-line argument summary: the first string argument, else compact JSON.
pub fn summarize_arguments(arguments: &serde_json::Map<String, Value>) -> String {
    for key in [
        "command", "path", "pattern", "url", "query", "code", "prompt",
    ] {
        if let Some(Value::String(s)) = arguments.get(key) {
            return one_line(s);
        }
    }
    arguments
        .values()
        .find_map(|v| v.as_str().map(one_line))
        .unwrap_or_else(|| one_line(&Value::Object(arguments.clone()).to_string()))
}

fn summarize_partial_args(text: &str) -> String {
    match serde_json::from_str::<serde_json::Map<String, Value>>(text) {
        Ok(map) => summarize_arguments(&map),
        Err(_) => one_line(text),
    }
}

fn one_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    let mut out: String = line.chars().take(160).collect();
    if line.chars().count() > 160 || text.trim().lines().count() > 1 {
        out.push('…');
    }
    out
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
