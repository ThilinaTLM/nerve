//! Which changes of a root conversation deserve the user's attention: the
//! tracker of `contracts/src/domains/core/attention.ts`. It belongs in
//! `nerve-contracts`, where the bell and the server can share it.

use std::collections::HashMap;

use nerve_contracts::{
    ConversationStatus, ConversationSummary, ConversationSummaryPendingInput,
    PushPayloadAttentionReason as Reason,
};

#[derive(Default)]
pub struct Tracker {
    previous: HashMap<String, ConversationSummary>,
}

fn busy(row: &ConversationSummary) -> bool {
    matches!(
        row.status,
        ConversationStatus::Running | ConversationStatus::Waiting
    ) || row.pending_work
}

fn asked(row: &ConversationSummary) -> Option<&ConversationSummaryPendingInput> {
    row.pending_input.as_ref()
}

/// The most urgent edge between two summaries: input, then failed or
/// interrupted, then finished.
fn edge(previous: &ConversationSummary, next: &ConversationSummary) -> Option<Reason> {
    if let Some(input) = asked(next)
        && asked(previous).map(|input| &input.tool_call_id) != Some(&input.tool_call_id)
    {
        return Some(Reason::Input);
    }
    if next.status == ConversationStatus::Failed && previous.status != ConversationStatus::Failed {
        return Some(Reason::Failed);
    }
    if next.status == ConversationStatus::Interrupted
        && previous.status != ConversationStatus::Interrupted
    {
        return Some(Reason::Interrupted);
    }
    // Finished only once nothing is left.
    (busy(previous)
        && next.status == ConversationStatus::Idle
        && !next.pending_work
        && next.pending_input.is_none())
    .then_some(Reason::Finished)
}

impl Tracker {
    /// Replaces the baseline without reporting anything.
    pub fn seed(&mut self, rows: impl IntoIterator<Item = ConversationSummary>) {
        self.previous = rows
            .into_iter()
            .filter(|row| row.parent_conversation_id.is_none())
            .map(|row| (row.id.clone(), row))
            .collect();
    }

    pub fn forget(&mut self, id: &str) {
        self.previous.remove(id);
    }

    /// The edge this summary crosses. Sub-agents only surface through their
    /// root's pending input, and the first summary of a conversation is quiet.
    pub fn observe(&mut self, summary: &ConversationSummary) -> Option<Reason> {
        if summary.parent_conversation_id.is_some() {
            return None;
        }
        let previous = self.previous.insert(summary.id.clone(), summary.clone())?;
        edge(&previous, summary)
    }
}
