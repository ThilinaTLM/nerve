//! At start: settle or continue what a crash or restart left, then allow runs.

use crate::engine::Engine;
use crate::error::Result;
use crate::inputs::Boundary;
use crate::store;
use serde_json::Value;

fn execution_start() -> Boundary {
    Boundary::ExecutionStart {
        execution_id: String::new(),
    }
}

impl Engine {
    /// Recovers every conversation and enables the scheduler. A conversation that cannot be
    /// read is reported and left alone.
    pub async fn start(&self) -> Result<()> {
        if let Err(error) = self.remove_unowned_conversation_directories().await {
            tracing::warn!(%error, "could not remove unowned conversation directories");
        }
        // Every conversation that passed, not only the recovered ones: recovering a
        // sub-agent queues a notice for a parent that may already have been visited.
        let mut healthy = Vec::new();
        for (id, _) in self.read_db(store::conversations::identities).await? {
            match self.recover_conversation(&id).await {
                Ok(true) => healthy.push(id),
                Ok(false) => {}
                Err(error) => self.report_failure(&id, "recovery", &error),
            }
        }
        self.set_enabled(true);
        for id in healthy {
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
        let commands = self.has_recoverable_commands(id).await?;
        // `None`: no such conversation. Open tool calls, running commands, an open
        // execution or queued input need recovery work.
        let needed = self
            .unit(move |unit| {
                if store::conversations::get(unit.db, &key)?.is_none() {
                    return Ok(None);
                }
                if store::tool_calls::count(unit.db, &key)? > 0
                    || commands
                    || unit.open_execution_id(&key)?.is_some()
                {
                    return Ok(Some(true));
                }
                // Damaged input takes the full path; the wake step reports it.
                Ok(Some(
                    unit.has_deliverable(&key, &execution_start())
                        .unwrap_or(true),
                ))
            })
            .await?;
        let Some(needed) = needed else {
            return Ok(false);
        };
        let key = id.to_owned();
        if !needed {
            return self.unit(move |unit| Ok(unit.refresh(&key, true))).await;
        }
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
