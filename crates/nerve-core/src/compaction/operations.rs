//! Compaction operations live in memory only; a restart forgets them. They may be changed
//! from a database job: they lock only memory and output.

use crate::change::Change;
use crate::engine::Engine;
use crate::error::{Error, Result};
use nerve_compat::json::WholeNumber as _;
use nerve_compat::utf16;
use nerve_contracts::{
    CompactionOperation, CompactionOperationReason as Reason, CompactionOperationStatus as Status,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const PREVIEW_UNITS: usize = 65_536;

#[derive(Default)]
pub(crate) struct Operations {
    operations: BTreeMap<String, CompactionOperation>,
    /// Kept after deletion: the same conversation id may be created again.
    revisions: BTreeMap<String, u64>,
    /// Conversations with a progress notice scheduled.
    scheduled: BTreeSet<String>,
}

impl Operations {
    fn next_revision(&mut self, id: &str) -> u64 {
        let revision = self.revisions.entry(id.to_owned()).or_default();
        *revision += 1;
        *revision
    }

    fn update(&mut self, id: &str, change: impl FnOnce(&mut CompactionOperation)) {
        let revision = self.next_revision(id);
        if let Some(operation) = self.operations.get_mut(id) {
            change(operation);
            operation.revision = revision;
        }
    }
}

fn tail(text: &str) -> String {
    let length = utf16::len(text);
    utf16::slice(text, length.saturating_sub(PREVIEW_UNITS) as i64, None)
}

fn busy(operation: Option<&CompactionOperation>) -> bool {
    operation
        .is_some_and(|operation| matches!(operation.status, Status::Running | Status::Stopping))
}

impl Engine {
    pub fn compaction(&self, conversation_id: &str) -> Option<CompactionOperation> {
        self.live()
            .compactions
            .operations
            .get(conversation_id)
            .cloned()
    }

    fn publish_compaction(&self, conversation_id: &str) {
        let compaction = {
            let mut live = self.live();
            live.compactions.scheduled.remove(conversation_id);
            live.compactions.operations.get(conversation_id).cloned()
        };
        if let Some(compaction) = compaction {
            let change = Change::CompactionChanged {
                conversation_id: conversation_id.to_owned(),
                compaction,
            };
            self.publish_committed(vec![change], &BTreeSet::new());
        }
    }

    pub(crate) fn assert_compaction_idle(&self, conversation_id: &str) -> Result<()> {
        if busy(self.live().compactions.operations.get(conversation_id)) {
            return Err(Error::conflict("Conversation is compacting context"));
        }
        Ok(())
    }

    fn operation(
        &self,
        id: String,
        revision: u64,
        reason: Reason,
        status: Status,
        head_event_id: Option<String>,
        execution_id: Option<String>,
    ) -> Option<CompactionOperation> {
        let mut value = json!({
            "id": id,
            "revision": revision,
            "reason": reason,
            "status": status,
            "startedAt": self.now(),
            "headEventId": head_event_id,
            "attempt": 1,
            "summaryPreview": "",
        });
        if let Some(execution_id) = execution_id {
            value["executionId"] = execution_id.into();
        }
        serde_json::from_value(value).ok()
    }

    /// Queues a manual compaction behind the inputs accepted before `input_sequence`.
    pub(crate) fn queue_compaction(
        &self,
        conversation_id: &str,
        input_sequence: u64,
        head_event_id: Option<String>,
    ) {
        let id = self.new_id("evt");
        {
            let mut live = self.live();
            let current = live.compactions.operations.get(conversation_id);
            if busy(current) || current.is_some_and(|current| current.status == Status::Queued) {
                return;
            }
            let revision = live.compactions.next_revision(conversation_id);
            let Some(mut operation) = self.operation(
                id,
                revision,
                Reason::Manual,
                Status::Queued,
                head_event_id,
                None,
            ) else {
                return;
            };
            operation.input_sequence = Some(input_sequence);
            live.compactions
                .operations
                .insert(conversation_id.to_owned(), operation);
        }
        self.publish_compaction(conversation_id);
    }

    pub(crate) fn pending_compaction(&self, conversation_id: &str) -> Option<CompactionOperation> {
        self.compaction(conversation_id)
            .filter(|operation| operation.status == Status::Queued)
    }

    /// The place of a queued operation among the inputs: those with a lower acceptance
    /// sequence go first.
    pub(crate) fn compaction_place(&self, conversation_id: &str) -> Option<u64> {
        self.pending_compaction(conversation_id)
            .map(|operation| operation.input_sequence.unwrap_or_default())
    }

    pub(crate) fn begin_compaction(
        &self,
        conversation_id: &str,
        operation_id: &str,
        execution_id: Option<String>,
        head_event_id: Option<String>,
    ) -> Option<CompactionOperation> {
        let now = self.now();
        {
            let mut live = self.live();
            let queued = live
                .compactions
                .operations
                .get(conversation_id)
                .is_some_and(|operation| {
                    operation.id == operation_id && operation.status == Status::Queued
                });
            if !queued {
                return None;
            }
            live.compactions.update(conversation_id, |operation| {
                operation.input_sequence = None;
                if execution_id.is_some() {
                    operation.execution_id = execution_id;
                }
                operation.head_event_id = head_event_id;
                operation.status = Status::Running;
                operation.started_at = now;
            });
        }
        self.publish_compaction(conversation_id);
        self.compaction(conversation_id)
    }

    pub(crate) fn cancel_queued_compaction(&self, conversation_id: &str) {
        if self.pending_compaction(conversation_id).is_none() {
            return;
        }
        let now = self.now();
        {
            let mut live = self.live();
            live.compactions.update(conversation_id, |operation| {
                operation.input_sequence = None;
                operation.status = Status::Cancelled;
                operation.ended_at = Some(now);
            });
        }
        self.publish_compaction(conversation_id);
    }

    /// An automatic compaction; it takes over a queued operation's id.
    pub(crate) fn start_compaction(
        &self,
        conversation_id: &str,
        reason: Reason,
        head_event_id: Option<String>,
        execution_id: Option<String>,
    ) -> Result<CompactionOperation> {
        self.assert_compaction_idle(conversation_id)?;
        let fresh = self.new_id("evt");
        let operation = {
            let mut live = self.live();
            let id = live
                .compactions
                .operations
                .get(conversation_id)
                .filter(|operation| operation.status == Status::Queued)
                .map_or(fresh, |operation| operation.id.clone());
            let revision = live.compactions.next_revision(conversation_id);
            let operation = self
                .operation(
                    id,
                    revision,
                    reason,
                    Status::Running,
                    head_event_id,
                    execution_id,
                )
                .ok_or_else(|| Error::internal("Could not record the compaction"))?;
            live.compactions
                .operations
                .insert(conversation_id.to_owned(), operation.clone());
            operation
        };
        self.publish_compaction(conversation_id);
        Ok(operation)
    }

    /// Summary progress; published at most every 50 ms.
    pub(crate) fn compaction_progress(
        &self,
        conversation_id: &str,
        operation_id: &str,
        attempt: u8,
        text: &str,
    ) {
        {
            let mut live = self.live();
            let Some(current) = live.compactions.operations.get(conversation_id) else {
                return;
            };
            let previous = serde_json::to_value(&current.attempt)
                .ok()
                .and_then(|value| value.whole_u64())
                .unwrap_or(1);
            if current.id != operation_id
                || current.status != Status::Running
                || !(1..=2).contains(&attempt)
                || u64::from(attempt) < previous
            {
                return;
            }
            let preview = tail(text);
            live.compactions.update(conversation_id, |operation| {
                if let Ok(value) = serde_json::from_value(json!(attempt)) {
                    operation.attempt = value;
                }
                operation.summary_preview = preview;
            });
            if !live
                .compactions
                .scheduled
                .insert(conversation_id.to_owned())
            {
                return;
            }
        }
        let engine = self.clone();
        let id = conversation_id.to_owned();
        self.spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let due = engine.live().compactions.scheduled.contains(&id);
            if due {
                engine.publish_compaction(&id);
            }
        });
    }

    pub(crate) fn stopping_compaction(&self, conversation_id: &str, operation_id: &str) {
        {
            let mut live = self.live();
            let running = live
                .compactions
                .operations
                .get(conversation_id)
                .is_some_and(|operation| {
                    operation.id == operation_id && operation.status == Status::Running
                });
            if !running {
                return;
            }
            live.compactions.update(conversation_id, |operation| {
                operation.status = Status::Stopping;
            });
        }
        self.publish_compaction(conversation_id);
    }

    /// Ends a running or stopping operation: `completed` with its summary, `failed` with
    /// its message, or `cancelled`.
    pub(crate) fn settle_compaction(
        &self,
        conversation_id: &str,
        operation_id: &str,
        status: Status,
        text: Option<&str>,
    ) {
        self.end_compaction(conversation_id, operation_id, |operation| {
            operation.status = status;
            if status == Status::Completed {
                operation.event_id = Some(operation.id.clone());
                operation.summary_preview = tail(text.unwrap_or_default());
            } else if status == Status::Failed {
                operation.error_message = text.map(str::to_owned);
            }
        });
    }

    pub(crate) fn settle_nothing_to_compact(
        &self,
        conversation_id: &str,
        operation_id: &str,
        message: &str,
    ) {
        self.end_compaction(conversation_id, operation_id, |operation| {
            operation.status = Status::Failed;
            operation.error_message = Some(message.to_owned());
            operation.nothing_to_compact = Some(true);
        });
    }

    fn end_compaction(
        &self,
        conversation_id: &str,
        operation_id: &str,
        change: impl FnOnce(&mut CompactionOperation),
    ) {
        let now = self.now();
        {
            let mut live = self.live();
            let current = live.compactions.operations.get(conversation_id);
            if !busy(current) || current.is_none_or(|current| current.id != operation_id) {
                return;
            }
            live.compactions.update(conversation_id, |operation| {
                operation.ended_at = Some(now);
                change(operation);
            });
        }
        self.publish_compaction(conversation_id);
    }

    pub(crate) fn delete_compaction(&self, conversation_id: &str) {
        let mut live = self.live();
        live.compactions.scheduled.remove(conversation_id);
        live.compactions.operations.remove(conversation_id);
    }
}
