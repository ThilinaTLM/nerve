//! At start: settle or continue what a crash or restart left, then allow runs.

use crate::engine::Engine;
use crate::error::Result;
use crate::inputs::Boundary;
use crate::store;
use crate::unit::Unit;
use nerve_contracts::{Conversation, ConversationStatus};
use serde_json::Value;
use std::collections::BTreeSet;

fn execution_start() -> Boundary {
    Boundary::ExecutionStart {
        execution_id: String::new(),
    }
}

/// What a conversation needs at start.
enum Work {
    None,
    /// Its stored status is behind its history.
    Status,
    /// Open tool calls, running commands, an open execution or queued input.
    Recovery,
    /// No such conversation.
    Missing,
}

/// The conversations left after the idle ones were settled.
struct Triage {
    /// With work to recover, or not readable.
    busy: Vec<String>,
    /// Already reported.
    failed: BTreeSet<String>,
}

impl Unit<'_> {
    fn settle_idle(&mut self, ids: Vec<String>) -> Triage {
        let mut triage = Triage {
            busy: Vec::new(),
            failed: BTreeSet::new(),
        };
        for id in ids {
            match self.work_of(&id) {
                Ok(Work::None) => {}
                Ok(Work::Status) => {
                    if !self.refresh(&id, true) {
                        triage.failed.insert(id);
                    }
                }
                // An error is met again, and reported, when it is recovered by itself.
                Ok(Work::Recovery | Work::Missing) | Err(_) => triage.busy.push(id),
            }
        }
        triage
    }

    fn work_of(&mut self, id: &str) -> Result<Work> {
        let Some(conversation) = store::conversations::get(self.db, id)? else {
            return Ok(Work::Missing);
        };
        let settled = self.is_settled(&conversation)?;
        if store::tool_calls::count(self.db, id)? > 0
            || store::async_bash::any_running(self.db, id)?
            || (!settled && self.open_execution_id(id)?.is_some())
        {
            return Ok(Work::Recovery);
        }
        // Damaged input takes the full path; the wake step reports it. Queued input of a
        // paused conversation waits for the user.
        let input = self
            .has_deliverable(id, &execution_start())
            .map_or(true, |deliverable| deliverable && !conversation.paused);
        Ok(match (input, settled) {
            (true, _) => Work::Recovery,
            (false, true) => Work::None,
            (false, false) => Work::Status,
        })
    }

    /// Whether the stored status covers the last event and says that nothing is open. Both
    /// are written with the event, so this needs no event, only an index.
    fn is_settled(&self, conversation: &Conversation) -> Result<bool> {
        Ok(matches!(
            conversation.status,
            ConversationStatus::Idle | ConversationStatus::Failed | ConversationStatus::Interrupted
        ) && store::events::last_sequence(self.db, &conversation.id)?
            == conversation.status_event_sequence)
    }
}

impl Engine {
    /// Recovers every conversation and enables the scheduler. A conversation that cannot be
    /// read is reported and left alone.
    pub async fn start(&self) -> Result<()> {
        if let Err(error) = self.remove_unowned_conversation_directories().await {
            tracing::warn!(%error, "could not remove unowned conversation directories");
        }
        let ids: Vec<String> = self
            .read_db(store::conversations::identities)
            .await?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        // Almost every conversation is idle. One transaction settles all of those; one for
        // each would make the start grow by several database jobs a conversation.
        let all = ids.clone();
        let triage = self
            .unit(move |unit| Ok(unit.settle_idle(all)))
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "could not settle the idle conversations together");
                Triage {
                    busy: ids,
                    failed: BTreeSet::new(),
                }
            });
        let mut failed = triage.failed;
        for id in triage.busy {
            match self.recover_conversation(&id).await {
                Ok(true) => {}
                Ok(false) => {
                    failed.insert(id);
                }
                Err(error) => {
                    self.report_failure(&id, "recovery", &error);
                    failed.insert(id);
                }
            }
        }
        self.set_enabled(true);
        // Every conversation with queued input that passed, not only the recovered ones, and
        // read now: recovering queues notices for parents already visited, and a replayed
        // `subagent_prompt` creates children that the first list did not hold.
        for id in self.read_db(store::inputs::conversations).await? {
            if failed.contains(&id) {
                continue;
            }
            let key = id.clone();
            // Recovery only starts providers for queued input, never to repair an old
            // execution.
            let woken = self
                .unit(move |unit| {
                    if unit.has_deliverable(&key, &execution_start())? {
                        unit.wake(&key)?;
                    }
                    Ok(())
                })
                .await;
            if let Err(error) = woken {
                self.report_failure(&id, "recovery.wake", &error);
            }
        }
        Ok(())
    }

    async fn recover_conversation(&self, id: &str) -> Result<bool> {
        let key = id.to_owned();
        match self.unit(move |unit| unit.work_of(&key)).await? {
            Work::Missing => return Ok(false),
            Work::None => return Ok(true),
            Work::Status => {
                let key = id.to_owned();
                return self.unit(move |unit| Ok(unit.refresh(&key, true))).await;
            }
            Work::Recovery => {}
        }
        let key = id.to_owned();
        // Never resume or settle work in a conversation whose history no longer parses.
        // Validation reads the whole history, so idle conversations skip it.
        self.read_db(move |db| store::events::validate(db, &key))
            .await?;
        self.recover_calls(Some(id)).await?;
        self.recover_commands(id).await?;
        let key = id.to_owned();
        self.unit(move |unit| {
            if let Some(execution) = unit.open_execution_id(&key)?
                && store::tool_calls::count(unit.db, &key)? == 0
            {
                unit.transition(&key, "interrupted", &execution, Value::Null)?;
                return Ok(true);
            }
            Ok(unit.refresh(&key, true))
        })
        .await
    }
}
