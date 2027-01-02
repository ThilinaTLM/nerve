//! Run slots: one run or standalone compaction per conversation, and pause, stop and force
//! push.

use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::event::Event;
use crate::inputs::Boundary;
use crate::live::{Cancel, Reason, Slot};
use crate::store;
use crate::unit::Unit;
use nerve_contracts::ConversationEventType;
use serde_json::Value;
use tokio::sync::watch;

pub(crate) const STOPPED_CALL_TEXT: &str =
    "Tool call cancelled by the user. Effects already performed are not undone.";
const REPLACED_CALL_TEXT: &str =
    "Tool call cancelled for a replacement prompt. Effects already performed are not undone.";

/// Whether the user ended the run with an answer among these events: a rejected plan, or
/// questions dismissed with `stop`.
pub(crate) fn ended_by_user(events: &[Event]) -> bool {
    events.iter().any(|event| {
        event.kind == ConversationEventType::ToolCallResponse
            && event.text("outcome") == Some("completed")
            && ends_run(&event.payload["interactionResolution"])
    })
}

fn ends_run(resolution: &Value) -> bool {
    match resolution["kind"].as_str() {
        Some("plan_review") => resolution["decision"] == "reject",
        Some("user_input") => resolution["dismissed"] == true && resolution["stop"] == true,
        _ => false,
    }
}

impl Unit<'_> {
    /// Starts a run if something is waiting for one.
    pub fn wake(&mut self, conversation_id: &str) -> Result<()> {
        self.launch(conversation_id, false)
    }

    fn launch(&mut self, id: &str, explicit: bool) -> Result<()> {
        if !self.engine.enabled() || self.processing(id) || self.is_stopping(id) {
            return Ok(());
        }
        let Some(conversation) = store::conversations::get(self.db, id)? else {
            return if explicit {
                Err(Error::not_found("Conversation not found"))
            } else {
                Ok(())
            };
        };
        if store::tool_calls::count(self.db, id)? != 0 {
            return Ok(());
        }
        let mut existing = self.open_execution_id(id)?;
        // Inputs queued before the compaction that would start a run go first.
        let pending = match self.engine.pending_compaction(id) {
            Some((_, after)) => {
                let start = Boundary::ExecutionStart {
                    execution_id: String::new(),
                };
                conversation.paused
                    || !self
                        .eligible(id, &start, Some(after))?
                        .iter()
                        .any(|input| input.wake_when_idle)
            }
            None => false,
        };
        // Restored calls have no live runner. Complete the execution only after all sibling
        // tools settle; later wakes must not leave one open that the user ended.
        if !pending
            && let Some(open) = &existing
            && let Some(started) = store::events::get(self.db, open)?
            && ended_by_user(&store::events::since(self.db, id, started.sequence)?)
        {
            self.transition(id, "completed", open, Value::Null)?;
            existing = None;
        }
        if !pending && conversation.paused {
            return Ok(());
        }
        if !pending && !explicit && existing.is_none() {
            let start = Boundary::ExecutionStart {
                execution_id: String::new(),
            };
            let wakes = store::inputs::list(self.db, id)?
                .iter()
                .any(|input| input.wake_when_idle);
            if !wakes || !self.has_deliverable(id, &start)? {
                return Ok(());
            }
        }
        // Reserve before the run appends events or delivery emits a wake.
        let cancel = Cancel::default();
        let (done, finished) = watch::channel(());
        let id = id.to_owned();
        self.claimed.insert(id.clone());
        let slot = Slot {
            cancel: cancel.clone(),
            done: finished,
        };
        let key = id.clone();
        self.memory(move |live| {
            live.slots.insert(key, slot);
        });
        self.refresh(&id, true);
        self.after(move |engine| {
            let engine = engine.clone();
            engine.clone().spawn(async move {
                engine.run_slot(id, cancel, pending, existing).await;
                drop(done);
            });
        });
        Ok(())
    }

    pub fn set_paused(&mut self, id: &str, paused: bool) -> Result<()> {
        let current = store::conversations::get(self.db, id)?
            .ok_or_else(|| Error::not_found("Conversation not found"))?;
        if current.paused == paused {
            return Ok(());
        }
        store::conversations::modify(self.db, id, |conversation| conversation.paused = paused)?;
        self.publish_summary(id);
        Ok(())
    }

    /// Stores the outcome before anything is aborted, so a crash in between cannot resume
    /// the work. `ids` are lead first: a paused lead gets no child notices.
    fn mark_cancelled(&mut self, ids: &[String], pause: bool) -> Result<()> {
        for id in ids {
            self.stopping.insert(id.clone());
        }
        if pause {
            for id in ids {
                self.set_paused(id, true)?;
            }
        }
        for id in ids {
            if let Some(execution) = self.open_execution_id(id)? {
                self.transition(id, "cancelled", &execution, Value::Null)?;
            }
        }
        let reason = if pause {
            Reason::Stop
        } else {
            Reason::ForcePush
        };
        for id in ids {
            self.cancel_slot(id, reason);
            let key = id.clone();
            self.memory(move |live| *live.stopping.entry(key).or_default() += 1);
        }
        Ok(())
    }

    /// Input submitted while the stop was under way found the conversation stopping, and
    /// nothing else would start it (the reference leaves it queued until the next action).
    fn wake_released(&mut self, id: &str) {
        let id = id.to_owned();
        self.after(move |engine| {
            let engine = engine.clone();
            engine.clone().spawn(async move {
                let key = id.clone();
                if let Err(error) = engine.unit(move |unit| unit.wake(&key)).await {
                    engine.report_failure(&id, "stop.wake", &error);
                }
            });
        });
    }

    pub(crate) fn release_stopping(&mut self, id: &str) {
        let key = id.to_owned();
        self.memory(move |live| {
            if let std::collections::btree_map::Entry::Occupied(mut entry) =
                live.stopping.entry(key)
            {
                *entry.get_mut() -= 1;
                if *entry.get() == 0 {
                    entry.remove();
                }
            }
        });
    }
}

impl Engine {
    async fn run_slot(
        &self,
        id: String,
        cancel: Cancel,
        standalone: bool,
        existing: Option<String>,
    ) {
        let result = if standalone {
            self.compact_standalone(&id, &cancel).await
        } else {
            self.run(&id, &cancel, existing).await
        };
        if let Err(error) = result {
            tracing::error!(conversation_id = %id, %error, "conversation run failed");
        }
        let released = self
            .unit(move |unit| {
                unit.released.insert(id.clone());
                let key = id.clone();
                unit.memory(move |live| {
                    live.slots.remove(&key);
                });
                if !unit.is_stopping(&id) {
                    unit.wake(&id)?;
                }
                if !unit.claimed.contains(&id) {
                    unit.refresh(&id, true);
                }
                Ok(())
            })
            .await;
        if let Err(error) = released {
            tracing::error!(%error, "could not release a run slot");
        }
    }

    pub async fn pause(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.unit(move |unit| {
            unit.engine.cancel_warming(&id);
            unit.set_paused(&id, true)
        })
        .await
    }

    pub async fn resume(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.unit(move |unit| {
            unit.set_paused(&id, false)?;
            unit.wake(&id)
        })
        .await
    }

    /// Unpauses and starts a run even without input.
    pub async fn continue_run(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.unit(move |unit| {
            unit.set_paused(&id, false)?;
            unit.launch(&id, true)
        })
        .await
    }

    /// Stops the conversation and all its descendants, and their background commands.
    pub async fn stop(&self, id: &str) -> Result<()> {
        let root = id.to_owned();
        let ids = self
            .unit(move |unit| {
                if store::conversations::get(unit.db, &root)?.is_none() {
                    return Ok(Vec::new());
                }
                let mut ids = vec![root.clone()];
                ids.extend(store::conversations::descendant_ids(unit.db, &root)?);
                unit.mark_cancelled(&ids, true)?;
                Ok(ids)
            })
            .await?;
        if ids.is_empty() {
            return Ok(());
        }
        for id in &ids {
            self.abort_compaction(id);
        }
        let results =
            futures::future::join_all(ids.iter().map(|id| self.cancel_one(id, STOPPED_CALL_TEXT)))
                .await;
        results.into_iter().collect::<Result<()>>()?;
        self.cancel_commands(&ids).await
    }

    /// Replaces the running prompt: cancels only this conversation, keeps its background
    /// commands and continues if input is deliverable.
    pub async fn force_push(&self, id: &str) -> Result<()> {
        let key = id.to_owned();
        self.unit(move |unit| unit.mark_cancelled(std::slice::from_ref(&key), false))
            .await?;
        self.abort_compaction(id);
        self.cancel_one(id, REPLACED_CALL_TEXT).await?;
        let id = id.to_owned();
        self.unit(move |unit| {
            unit.set_paused(&id, false)?;
            let start = Boundary::ExecutionStart {
                execution_id: String::new(),
            };
            if unit.has_deliverable(&id, &start)? {
                unit.launch(&id, true)?;
            }
            Ok(())
        })
        .await
    }

    fn abort_compaction(&self, id: &str) {
        self.cancel_queued_compaction(id);
        if let Some(operation) = self.compaction(id) {
            self.stopping_compaction(id, &operation.id);
        }
    }

    /// Cancels the open calls, waits for the slot and lifts the stop mark.
    async fn cancel_one(&self, id: &str, reason: &str) -> Result<()> {
        let done = self.live().slots.get(id).map(|slot| slot.done.clone());
        let cancelled = self.cancel_calls(id, reason).await;
        if let Some(mut done) = done {
            let _ = done.changed().await;
        }
        let id = id.to_owned();
        self.unit(move |unit| {
            unit.release_stopping(&id);
            unit.refresh(&id, true);
            unit.wake_released(&id);
            Ok(())
        })
        .await?;
        cancelled
    }

    /// Queues a manual compaction.
    pub async fn compact(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.unit(move |unit| {
            let conversation = store::conversations::get(unit.db, &id)?
                .ok_or_else(|| Error::not_found("Conversation not found"))?;
            unit.engine.queue_compaction(
                &id,
                conversation.next_input_sequence,
                conversation.head_event_id,
            );
            unit.wake(&id)
        })
        .await
    }

    pub fn cancel_compaction(&self, id: &str) {
        self.cancel_queued_compaction(id);
    }

    /// Stopping marks, slots and open rows: whether a run is possible or under way.
    pub(crate) fn is_executing(&self, id: &str) -> bool {
        let live = self.live();
        live.slots.contains_key(id) || live.stopping.contains_key(id)
    }
}
