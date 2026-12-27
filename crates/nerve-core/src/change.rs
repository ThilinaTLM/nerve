//! What the engine tells the outside: every stored change and all live output.

use crate::event::Event;
use nerve_contracts::{
    AsyncBash, CompactionOperation, ConversationHistoryConfig, ConversationSummary, LiveDelta,
    QueuedInput, ToolCall,
};

#[derive(Debug, Clone, PartialEq)]
pub enum ToolCallChange {
    Updated(Box<ToolCall>),
    Removed { id: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    CompactionChanged {
        conversation_id: String,
        compaction: CompactionOperation,
    },
    EventAppended {
        conversation_id: String,
        event: Event,
    },
    HeadChanged {
        conversation_id: String,
        head_event_id: Option<String>,
    },
    ConversationChanged {
        summary: Box<ConversationSummary>,
    },
    ConfigChanged {
        conversation_id: String,
        config: Box<ConversationHistoryConfig>,
    },
    ToolCallChanged {
        conversation_id: String,
        tool_call: ToolCallChange,
    },
    QueueChanged {
        conversation_id: String,
        queue: Vec<QueuedInput>,
    },
    AsyncBashChanged {
        conversation_id: String,
        async_bash: Vec<AsyncBash>,
    },
    ConversationDeleted {
        conversation_id: String,
    },
    Live {
        conversation_id: String,
        delta: LiveDelta,
    },
}

/// Receives all changes in the one order they happened. `send` is called while the engine
/// holds its output lock: it must only hand the change on, never wait or call back.
pub trait ChangeSink: Send + Sync {
    fn send(&self, change: Change);
}
