//! The conversation transcript model: stored events on the head path plus live
//! drafts, reduced incrementally into rows. Pure data, no GPUI.
//!
//! Appending an event or applying a live delta updates only the rows it
//! touches and reports them as [`RowChange`]s; the view applies those to its
//! list instead of diffing the whole conversation.

pub mod activity;
pub mod fold;
mod messages;
pub mod notice;
mod reducer;
pub mod rows;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use nerve_client::contracts::{
    ConversationEvent, ConversationEventToolCallResponsePayloadOutcome as Outcome, LiveDelta,
    ToolCall, ToolCallInteraction, ToolCallState,
};

pub use messages::{RunContext, parse_ms};
pub use reducer::older_than;
use rows::ToolSupervision;
pub use rows::{LiveOutput, Row, RowChange, RowKey, ToolKey, ToolStatus};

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
    supervision: Option<ToolSupervision>,
    started_at: Option<String>,
    live: LiveOutput,
}

/// The stored event behind a row, for the transcript menu: Rewind and Fork
/// act on `event_id`, Edit message rewinds to `previous_event_id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub event_id: String,
    pub previous_event_id: Option<String>,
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
    pub activity: Option<String>,
    /// Notices, queued prompts and the activity row's state.
    msg: messages::MessageState,
    /// The stored event of each stored row; a tool row's is its response
    /// once settled (the web's `anchorEntryId`). Drafts have none.
    anchors: HashMap<RowKey, Anchor>,
    /// Cache refreshes on the path → the event before them. They are hidden,
    /// so an anchor's previous event skips them, as the web's tree does.
    cache_warms: HashMap<String, Option<String>>,
    /// While loading stored history: the calls that exist (answered, or in
    /// the snapshot). A stored call outside it never ran on this path (a
    /// fork copies the active path), and the web shows no card for it.
    announced: Option<HashSet<ToolKey>>,
    /// Run-status rows → the run they report (the menu's Copy ID).
    run_ids: HashMap<RowKey, String>,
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
            activity: None,
            msg: messages::MessageState::default(),
            anchors: HashMap::new(),
            cache_warms: HashMap::new(),
            announced: None,
            run_ids: HashMap::new(),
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

    /// A conversation as loaded: `history` plus the snapshot's open calls.
    /// Stored calls with neither a response nor an open call get no row.
    pub fn loaded(
        history: Vec<ConversationEvent>,
        head: Option<String>,
        calls: Vec<ToolCall>,
    ) -> Self {
        let mut announced = reducer::announced_calls(&history);
        announced.extend(calls.iter().map(reducer::call_key));
        let mut transcript = Self {
            announced: Some(announced),
            ..Self::default()
        };
        for event in history.into_iter().rev() {
            transcript.ingest(event, false);
        }
        transcript.announced = None;
        for call in calls {
            transcript.tool_state(call);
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

    /// Calls on this path whose external outcome is unknown.
    pub fn unknown_outcomes(&self) -> impl Iterator<Item = &RowKey> {
        self.rows
            .iter()
            .filter(|row| matches!(&row.kind, rows::RowKind::Tool(tool) if tool.outcome_unknown))
            .map(|row| &row.key)
    }

    pub fn rows(&self) -> &[Rc<Row>] {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn index_of(&self, key: &RowKey) -> Option<usize> {
        self.index.get(key).copied()
    }

    /// The stored event behind the row with `key`; `None` for drafts.
    pub fn anchor(&self, key: &RowKey) -> Option<&Anchor> {
        self.anchors.get(key)
    }

    /// The run a run-status row reports.
    pub fn run_id(&self, key: &RowKey) -> Option<&str> {
        self.run_ids.get(key).map(String::as_str)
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
        // The history is read after the snapshot, so it can already hold
        // events that the stream replays from the snapshot's sequence.
        if self.has_event(&id) {
            self.head = Some(id);
            return Vec::new();
        }
        let start = self.pending.len();
        self.ingest(event, true);
        self.head = Some(id);
        self.pending[start..].to_vec()
    }

    /// Applies a live delta. Only the draft rows at the tail change, except
    /// for tool output, which updates its call's row.
    pub fn apply_live(&mut self, delta: LiveDelta) -> Vec<RowChange> {
        // Output means the run went on: a retry countdown is over.
        if !matches!(delta, LiveDelta::ExecutionActivity { .. }) {
            self.msg.retry = None;
        }
        let start = self.pending.len();
        self.live(delta);
        self.pending[start..].to_vec()
    }

    /// Records a call's state and interaction from the snapshot or a notice.
    pub fn set_tool_state(&mut self, call: ToolCall) -> Vec<RowChange> {
        let start = self.pending.len();
        self.tool_state(call);
        self.pending[start..].to_vec()
    }

    pub fn remove_tool_state(&mut self, tool_call_id: &str) -> Vec<RowChange> {
        let start = self.pending.len();
        self.clear_tool_state(tool_call_id);
        self.pending[start..].to_vec()
    }

    /// Clears live state (on a terminal execution state or a reconnect).
    pub fn clear_live(&mut self) -> Vec<RowChange> {
        let start = self.pending.len();
        self.drafts.clear();
        self.activity = None;
        self.pending_live.clear();
        self.reconcile_drafts();
        self.pending[start..].to_vec()
    }

    /// Whether there are changes the view has not applied yet.
    pub fn has_changes(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Takes the changes the view has not applied yet.
    pub fn take_changes(&mut self) -> Vec<RowChange> {
        std::mem::take(&mut self.pending)
    }
}

fn outcome_unknown(outcome: Outcome) -> bool {
    outcome == Outcome::Indeterminate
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

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
