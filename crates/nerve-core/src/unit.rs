//! One write unit: a transaction, the client changes it records, the memory changes it
//! stages and the effects derived from them.

use crate::change::{Change, ToolCallChange};
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::live::{Live, Reason};
use crate::store;
use nerve_contracts::{ConversationEventType, ToolCall, ToolCallState};
use nerve_storage::db::rusqlite::Connection;
use serde_json::json;
use std::collections::BTreeSet;

type Memory = Box<dyn FnOnce(&mut Live) + Send>;
type After = Box<dyn FnOnce(&Engine) + Send>;

pub(crate) struct Unit<'a> {
    pub db: &'a Connection,
    pub engine: &'a Engine,
    changes: Vec<Change>,
    memory: Vec<Memory>,
    after: Vec<After>,
    /// Conversations to wake once the step that removed their tool call is done.
    wakes: Vec<String>,
    /// Slots taken and released by this unit, not yet in [`Live`].
    pub claimed: BTreeSet<String>,
    pub released: BTreeSet<String>,
    /// Stop marks added by this unit, not yet in [`Live`].
    pub stopping: BTreeSet<String>,
    /// Conversations whose execution ended: later live output of it is dropped.
    ended: BTreeSet<String>,
}

impl Engine {
    /// Runs `work` as one database job with a transaction. Its changes are published and
    /// its memory changes applied when it commits.
    pub(crate) fn unit<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Unit<'_>) -> Result<T> + Send + 'static,
    ) -> impl Future<Output = Result<T>> + Send + 'static {
        let engine = self.clone();
        self.db().call_critical(move |session| {
            session.transaction(|session| {
                let mut unit = Unit {
                    db: session.conn(),
                    engine: &engine,
                    changes: Vec::new(),
                    memory: Vec::new(),
                    after: Vec::new(),
                    wakes: Vec::new(),
                    claimed: BTreeSet::new(),
                    released: BTreeSet::new(),
                    stopping: BTreeSet::new(),
                    ended: BTreeSet::new(),
                };
                let value = work(&mut unit)?;
                unit.run_wakes()?;
                let Unit {
                    changes,
                    memory,
                    after,
                    ended,
                    ..
                } = unit;
                let engine = engine.clone();
                session.after_commit(move || {
                    if !memory.is_empty() {
                        let mut live = engine.live();
                        for apply in memory {
                            apply(&mut live);
                        }
                    }
                    engine.publish_committed(changes, &ended);
                    for effect in after {
                        effect(&engine);
                    }
                });
                Ok(value)
            })
        })
    }

    /// A database job that only reads.
    pub(crate) fn read_db<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
    ) -> impl Future<Output = Result<T>> + Send + 'static {
        self.db().call_critical(move |session| work(session.conn()))
    }
}

impl Unit<'_> {
    /// Records a change without derived effects.
    pub fn publish(&mut self, change: Change) {
        self.changes.push(change);
    }

    pub fn memory(&mut self, apply: impl FnOnce(&mut Live) + Send + 'static) {
        self.memory.push(Box::new(apply));
    }

    /// Runs after the commit, when memory and database agree.
    pub fn after(&mut self, effect: impl FnOnce(&Engine) + Send + 'static) {
        self.after.push(Box::new(effect));
    }

    pub fn end_live_output(&mut self, conversation_id: &str) {
        self.ended.insert(conversation_id.to_owned());
    }

    /// Records a change and everything derived from it, derived changes first.
    pub fn emit(&mut self, change: Change) -> Result<()> {
        match &change {
            Change::ConversationDeleted { conversation_id }
            | Change::HeadChanged {
                conversation_id, ..
            } => self.engine.cancel_warming(conversation_id),
            Change::EventAppended {
                conversation_id,
                event,
            } => {
                // The cached prefix no longer matches what the next request will send.
                if event.kind == ConversationEventType::Compaction {
                    self.engine.cancel_warming(conversation_id);
                }
                self.extract_references(event);
                self.refresh(conversation_id, true);
                if event.kind == ConversationEventType::UserMessage {
                    self.auto_title(conversation_id);
                }
            }
            Change::ToolCallChanged {
                conversation_id,
                tool_call,
            } => {
                // The oldest pending request can change without a status transition.
                self.refresh(conversation_id, false);
                self.publish_summary(conversation_id);
                if let ToolCallChange::Updated(call) = tool_call
                    && matches!(
                        call.state,
                        ToolCallState::AwaitingInput | ToolCallState::AwaitingApproval
                    )
                    && let Some(execution) = self.open_execution_id(conversation_id)?
                {
                    self.transition(
                        conversation_id,
                        "waiting",
                        &execution,
                        json!({ "waiting": { "toolCallId": call.id } }),
                    )?;
                }
            }
            _ => {}
        }
        let removed = match &change {
            Change::ToolCallChanged {
                conversation_id,
                tool_call: ToolCallChange::Removed { .. },
            } => Some(conversation_id.clone()),
            _ => None,
        };
        self.publish(change);
        if let Some(conversation_id) = removed {
            self.wake_later(&conversation_id);
        }
        Ok(())
    }

    pub fn emit_tool_call(&mut self, call: &ToolCall) -> Result<()> {
        self.emit(Change::ToolCallChanged {
            conversation_id: call.conversation_id.clone(),
            tool_call: ToolCallChange::Updated(Box::new(call.clone())),
        })
    }

    pub fn wake_later(&mut self, conversation_id: &str) {
        self.wakes.push(conversation_id.to_owned());
    }

    fn run_wakes(&mut self) -> Result<()> {
        while !self.wakes.is_empty() {
            for id in std::mem::take(&mut self.wakes) {
                self.wake(&id)?;
            }
        }
        Ok(())
    }

    /// The changed row and every ancestor whose derived activity may differ.
    pub fn publish_summary(&mut self, conversation_id: &str) {
        let mut seen = BTreeSet::new();
        let mut current = Some(conversation_id.to_owned());
        while let Some(id) = current {
            if !seen.insert(id.clone()) {
                break;
            }
            current = store::conversations::parent_id(self.db, &id).unwrap_or_default();
            match store::conversations::summary(self.db, &id) {
                Ok(Some(summary)) => self.publish(Change::ConversationChanged {
                    summary: Box::new(summary),
                }),
                Ok(None) => {}
                Err(error) => self.report_failure(&id, "publishSummary", &error),
            }
        }
    }

    pub fn report_failure(&mut self, conversation_id: &str, operation: &str, error: &Error) {
        self.engine
            .report_failure(conversation_id, operation, error);
    }

    /// Whether a run or standalone compaction holds the conversation's slot.
    pub fn processing(&self, conversation_id: &str) -> bool {
        self.claimed.contains(conversation_id)
            || (!self.released.contains(conversation_id)
                && self.engine.live().slots.contains_key(conversation_id))
    }

    pub fn is_stopping(&self, conversation_id: &str) -> bool {
        self.stopping.contains(conversation_id)
            || self.engine.live().stopping.contains_key(conversation_id)
    }

    pub fn cancel_slot(&mut self, conversation_id: &str, reason: Reason) {
        let id = conversation_id.to_owned();
        self.memory(move |live| {
            if let Some(slot) = live.slots.get(&id) {
                slot.cancel.cancel(reason);
            }
        });
    }
}
