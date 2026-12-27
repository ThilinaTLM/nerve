//! The rows of the transcript: stable keys, payloads per kind and the changes
//! the reducer reports to the view.
// Later work packages fill in the placeholder kinds; their fields are not read yet.
#![allow(dead_code)]

use std::ops::Range;

use nerve_client::contracts::ToolCallInteraction;
use serde_json::{Map, Value};

pub use super::activity::RunActivityView as ActivityState;
pub use super::notice::Notice;

/// Identity of a row for its whole life: the streamed draft keeps its key when
/// the stored event replaces it, so view state and measured height carry over.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RowKey {
    /// A stored user message or notice, or a stored assistant block whose
    /// event has no turn id (it never had drafts).
    Event {
        event_id: String,
        index: u32,
    },
    /// An assistant text or thinking block, draft or stored.
    Block {
        turn_id: String,
        index: u32,
    },
    Tool(ToolKey),
    /// A fold of settled calls and reasoning, keyed by its first member.
    Fold {
        first: Box<RowKey>,
    },
    Queued {
        input_id: String,
    },
    Activity,
}

/// A call has up to three ids (provider call id, daemon tool call id, and the
/// assistant event with a content index). The contract splits calls exactly:
/// a model-origin call always has a provider id, a user-origin call has none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ToolKey {
    /// A model-origin call: the provider call id (the `toolCall` block's `id`).
    Provider(String),
    /// A user-origin call: the daemon tool call id.
    Record(String),
}

impl RowKey {
    /// A string for element ids and logs, unique per key.
    pub fn id_string(&self) -> String {
        match self {
            Self::Event { event_id, index } => format!("event:{event_id}:{index}"),
            Self::Block { turn_id, index } => format!("block:{turn_id}:{index}"),
            Self::Tool(key) => format!("tool:{}", key.id_string()),
            Self::Fold { first } => format!("fold:{}", first.id_string()),
            Self::Queued { input_id } => format!("queued:{input_id}"),
            Self::Activity => "activity".to_string(),
        }
    }
}

impl ToolKey {
    pub fn id_string(&self) -> String {
        match self {
            Self::Provider(id) => format!("p:{id}"),
            Self::Record(id) => format!("r:{id}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: RowKey,
    /// Bumped on every change, so view caches compare a number, not contents.
    pub version: u64,
    pub kind: RowKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowKind {
    User {
        text: String,
        /// Waiting in the queue; `None` once delivered. A delivered message
        /// that came from the queue keeps the queued row's key.
        queued: Option<QueuedState>,
        /// The stored event; `None` while the prompt is only queued.
        event_id: Option<String>,
    },
    Text {
        text: String,
        streaming: bool,
    },
    /// Consecutive thinking blocks, one part per block.
    ThinkingGroup {
        parts: Vec<String>,
        streaming: bool,
        redacted: bool,
    },
    Tool(Box<ToolRow>),
    Fold(FoldSummary),
    /// A stored checkpoint, or the compaction in flight.
    Compaction(Notice),
    /// A failed model request that will retry, a failed or interrupted run.
    RunStatus(Notice),
    /// A background command or launch that finished.
    Task(Notice),
    /// Sub-agent updates, forks and other system events.
    System(Notice),
    /// Never produced: the web shows a tool-result error card only for a
    /// failed result without a call, and every response has a call row.
    ToolError(String),
    Activity(ActivityState),
}

/// A prompt waiting for its turn (`QueuedPromptRecord`).
#[derive(Clone, Debug, PartialEq)]
pub struct QueuedState {
    pub input_id: String,
    /// Behind running work: the dashed "queued" skin and its actions. A
    /// prompt that is about to start shows the normal skin, still with actions.
    pub waiting: bool,
}

/// A run of settled tool calls and finished reasoning shown as one row
/// (behaviour: `fold.rs`). Folds are made by `FoldedRows`, never by the
/// reducer.
#[derive(Clone, Debug, PartialEq)]
pub struct FoldSummary {
    /// The member rows (tool calls and thinking groups), in order.
    pub members: Vec<std::rc::Rc<Row>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStatus {
    /// Arguments are still streaming in.
    Drafting,
    Pending,
    AwaitingApproval,
    AwaitingInput,
    Running,
    Completed,
    Failed,
    Denied,
    Cancelled,
}

impl ToolStatus {
    /// The call has a stored response.
    pub fn is_settled(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Denied | Self::Cancelled
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewOverflow {
    pub hidden: f64,
    pub noun: String,
    /// `head`, `tail` or `mixed`: which end of the content is hidden.
    pub direction: Option<String>,
}

/// What the supervisor decided about a call (risk chip, planned operations).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolSupervision {
    /// The decision was `approval`.
    pub needs_approval: bool,
    pub effective_risk: Option<String>,
    pub operations: Vec<PlannedOperation>,
}

/// An operation the admission scan found in a call (`quick_script`).
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedOperation {
    pub operation: String,
    pub targets: Vec<String>,
    pub targets_known: bool,
    pub count: u64,
}

impl ToolSupervision {
    /// Reads the generated supervision payload (call or response) as JSON.
    pub fn from_value(value: &Value) -> Option<Self> {
        let record = value.as_object()?;
        let operations = record
            .get("operations")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|op| {
                        Some(PlannedOperation {
                            operation: op.get("operation")?.as_str()?.to_string(),
                            targets: op
                                .get("targets")
                                .and_then(Value::as_array)
                                .map(|t| {
                                    t.iter()
                                        .filter_map(|v| v.as_str().map(str::to_string))
                                        .collect()
                                })
                                .unwrap_or_default(),
                            targets_known: op
                                .get("targetsKnown")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                            count: op.get("count").and_then(Value::as_u64).unwrap_or(1),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            needs_approval: record.get("decision").and_then(Value::as_str) == Some("approval"),
            effective_risk: record
                .get("effectiveRisk")
                .and_then(Value::as_str)
                .map(str::to_string),
            operations,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolRow {
    /// Nerve could not tell whether the action happened, and did not repeat
    /// it.
    pub outcome_unknown: bool,
    pub key: ToolKey,
    /// The daemon's tool call id, once known.
    pub record_id: Option<String>,
    pub name: String,
    pub arguments: Map<String, Value>,
    /// The raw argument text while the call is drafting.
    pub partial_args: Option<String>,
    pub status: ToolStatus,
    pub args_preview: Value,
    pub result_preview: Value,
    pub overflow: Option<PreviewOverflow>,
    pub live_output: LiveOutput,
    /// Approval, question or plan review, from the snapshot and notices.
    pub interaction: Option<ToolCallInteraction>,
    /// The supervisor is still checking the call.
    pub supervising: bool,
    pub supervision: Option<ToolSupervision>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

/// Bytes kept per output stream, as in the web's `toolOutput`.
pub const LIVE_OUTPUT_LIMIT: usize = 64 * 1024;

/// The last [`LIVE_OUTPUT_LIMIT`] bytes of one stream.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputRing {
    text: String,
    /// Older output was dropped.
    truncated: bool,
}

impl OutputRing {
    pub fn push(&mut self, chunk: &str) {
        self.text.push_str(chunk);
        if self.text.len() > LIVE_OUTPUT_LIMIT {
            let mut cut = self.text.len() - LIVE_OUTPUT_LIMIT;
            while !self.text.is_char_boundary(cut) {
                cut += 1;
            }
            self.text.drain(..cut);
            self.truncated = true;
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn truncated(&self) -> bool {
        self.truncated
    }
}

/// Live tool output: every chunk in arrival order, and each named stream.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveOutput {
    combined: OutputRing,
    streams: Vec<(String, OutputRing)>,
}

impl LiveOutput {
    pub fn push(&mut self, stream: Option<&str>, chunk: &str) {
        self.combined.push(chunk);
        if let Some(name) = stream {
            match self.streams.iter_mut().find(|(n, _)| n == name) {
                Some((_, ring)) => ring.push(chunk),
                None => {
                    let mut ring = OutputRing::default();
                    ring.push(chunk);
                    self.streams.push((name.to_string(), ring));
                }
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.combined.text.is_empty()
    }

    /// All output in arrival order.
    pub fn combined(&self) -> &OutputRing {
        &self.combined
    }

    pub fn stream(&self, name: &str) -> Option<&OutputRing> {
        self.streams.iter().find(|(n, _)| n == name).map(|(_, r)| r)
    }
}

/// What the reducer did to the rows, for the view to apply to its list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowChange {
    /// `range` was replaced by `count` new rows.
    Splice { range: Range<usize>, count: usize },
    /// The row at this index changed in place.
    Updated(usize),
}

#[cfg(test)]
#[path = "tests/rows.rs"]
mod tests;
