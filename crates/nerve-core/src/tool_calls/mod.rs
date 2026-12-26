//! Tool calls: the open rows of a turn, their one worker each, and cancellation.

mod admission;
mod core_tools;
mod interactions;
mod settlement;

use nerve_compat::json::WholeNumber as _;
use crate::engine::Engine;
use crate::error::Result;
use crate::event::Event;
use crate::live::{Cancel, Reason, Worker};
use crate::store;
use crate::unit::Unit;
use nerve_contracts::{ToolCall, ToolCallState};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use tokio::sync::{oneshot, watch};

/// Tools the engine runs itself, in the order a model is offered them: a different
/// order would miss the provider's prompt cache.
pub(crate) const CORE_TOOLS: &[&str] = &[
    "ask_user",
    "plan_present",
    "subagent_prompt",
    "subagent_status",
    "subagent_stop",
    "async_bash",
];

/// Marks a call naming a tool its request did not offer. It lives in the row's supervision,
/// which the response leaves out.
const UNADVERTISED: &str = "unadvertised";

fn not_offered(tool_name: &str) -> String {
    format!("{tool_name}: not available in this conversation")
}

fn is_unadvertised(call: &ToolCall) -> bool {
    call.supervision
        .as_ref()
        .is_some_and(|supervision| supervision.authority["role"] == UNADVERTISED)
}

fn is_waiting(state: ToolCallState) -> bool {
    matches!(
        state,
        ToolCallState::AwaitingInput | ToolCallState::AwaitingApproval
    )
}

impl Unit<'_> {
    /// One row per tool call of the response that has none and has not settled.
    pub fn create_calls(
        &mut self,
        conversation_id: &str,
        turn_id: &str,
        source: &Event,
        capture_id: Option<&str>,
        advertised: Option<&BTreeSet<String>>,
    ) -> Result<Vec<ToolCall>> {
        let existing: Vec<ToolCall> = store::tool_calls::list(self.db, conversation_id)?
            .into_iter()
            .filter(|call| call.assistant_event_id.as_deref() == Some(&source.id))
            .collect();
        if !existing.is_empty() {
            return Ok(existing);
        }
        let settled: HashSet<u64> = store::events::since(self.db, conversation_id, 0)?
            .iter()
            .filter(|event| event.text("assistantEventId") == Some(&source.id))
            .filter_map(|event| event.payload["contentIndex"].whole_u64())
            .collect();
        let mut rows = Vec::new();
        let blocks = source.payload["content"].as_array();
        for (index, block) in blocks.into_iter().flatten().enumerate() {
            let index = index as u64;
            if block["type"] != "toolCall" || settled.contains(&index) {
                continue;
            }
            let name = block["name"].as_str().unwrap_or_default();
            // Stored on the row: recovery must still refuse it after a restart.
            let supervision = advertised.filter(|tools| !tools.contains(name)).map(|_| {
                json!({
                    "decision": "deny",
                    "reason": not_offered(name),
                    "suggestedRules": [],
                    "authority": { "role": UNADVERTISED },
                })
            });
            let row: ToolCall = serde_json::from_value(json!({
                "id": self.engine.new_id("tool"),
                "conversationId": conversation_id,
                "turnId": turn_id,
                "providerCallId": block["id"],
                "assistantEventId": source.id,
                "contentIndex": index,
                "origin": "model",
                "toolName": name,
                "arguments": block["arguments"],
                "state": "supervising",
                "supervision": supervision,
                "interaction": Value::Null,
                "executionClaim": Value::Null,
                "updatedAt": self.engine.now(),
            }))?;
            store::tool_calls::insert(self.db, &row)?;
            if let Some(capture_id) = capture_id {
                let call = row.id.clone();
                let capture = capture_id.to_owned();
                self.memory(move |live| {
                    live.captures.insert(call, capture);
                });
            }
            rows.push(row);
        }
        Ok(rows)
    }

    /// Writes a changed row and publishes it.
    pub(crate) fn update_call(&mut self, call: &mut ToolCall) -> Result<()> {
        call.updated_at = self.engine.now();
        store::tool_calls::update(self.db, call)?;
        self.emit_tool_call(call)
    }

    fn is_call_stopping(&self, id: &str) -> bool {
        self.engine.live().stopping_calls.contains(id)
    }
}

impl Engine {
    pub(crate) async fn call(&self, id: &str) -> Result<Option<ToolCall>> {
        let id = id.to_owned();
        self.read_db(move |db| store::tool_calls::get(db, &id))
            .await
    }

    /// Whether the engine may no longer act for this call.
    fn call_stopping(&self, id: &str) -> bool {
        self.closed() || self.live().stopping_calls.contains(id)
    }

    /// Starts the workers and waits until each has settled its call or has paused.
    pub(crate) async fn start_calls(&self, ids: &[String]) -> Result<()> {
        let done: Vec<_> = ids.iter().filter_map(|id| self.start_call(id)).collect();
        for mut done in done {
            let _ = done.changed().await;
        }
        Ok(())
    }

    /// One worker per call. The result closes when the worker leaves.
    fn start_call(&self, id: &str) -> Option<watch::Receiver<()>> {
        if self.closed() {
            return None;
        }
        let (done, finished) = watch::channel(());
        let cancel = {
            let mut live = self.live();
            if live.stopping_calls.contains(id) {
                return None;
            }
            if let Some(worker) = live.workers.get_mut(id) {
                worker.rerun = true;
                return Some(worker.done.clone());
            }
            let cancel = Cancel::default();
            live.workers.insert(
                id.to_owned(),
                Worker {
                    cancel: cancel.clone(),
                    rerun: false,
                    done: finished.clone(),
                },
            );
            cancel
        };
        let engine = self.clone();
        let id = id.to_owned();
        // Not tracked: shutdown does not wait for a tool.
        self.spawn_untracked(async move {
            loop {
                engine.process_call(&id, &cancel).await;
                let mut live = engine.live();
                match live.workers.get_mut(&id) {
                    Some(worker) if worker.rerun && !cancel.is_cancelled() => worker.rerun = false,
                    _ => {
                        live.workers.remove(&id);
                        break;
                    }
                }
            }
            drop(done);
        });
        Some(finished)
    }

    /// Resolves when no row of the turn is left.
    pub(crate) async fn wait_for_turn(&self, conversation_id: &str, turn_id: &str) -> Result<()> {
        let key = (conversation_id.to_owned(), turn_id.to_owned());
        let waiter = self
            .unit(move |unit| {
                if store::tool_calls::count_turn(unit.db, &key.0, &key.1)? == 0 {
                    return Ok(None);
                }
                let (sender, receiver) = oneshot::channel();
                unit.memory(move |live| live.barriers.entry(key).or_default().push(sender));
                Ok(Some(receiver))
            })
            .await?;
        if let Some(waiter) = waiter {
            // A dropped sender means the conversation was discarded; the run is cancelled.
            let _ = waiter.await;
        }
        Ok(())
    }

    /// Cancels the open calls of a conversation and settles them.
    pub(crate) async fn cancel_calls(&self, conversation_id: &str, reason: &str) -> Result<()> {
        let key = conversation_id.to_owned();
        // Own every targeted call before abort listeners can wake any worker.
        let calls = self
            .unit(move |unit| {
                let calls = store::tool_calls::list(unit.db, &key)?;
                let mut live = unit.engine.live();
                for call in &calls {
                    live.stopping_calls.insert(call.id.clone());
                }
                Ok(calls)
            })
            .await?;
        {
            let live = self.live();
            for call in &calls {
                if let Some(worker) = live.workers.get(&call.id) {
                    worker.cancel.cancel(Reason::Stop);
                }
                if let Some(cancel) = live.resolving.get(&call.id) {
                    cancel.cancel(Reason::Stop);
                }
            }
        }
        let results = futures::future::join_all(calls.iter().map(|call| async move {
            let Some(current) = self.call(&call.id).await? else {
                self.live().stopping_calls.remove(&call.id);
                return Ok(());
            };
            // Settlement deduplication preserves a result already owned before cancellation.
            let claim = current.execution_claim.clone();
            let settled = self
                .settle(&current, "cancelled", json!({ "content": reason }), claim)
                .await;
            // Retained rows stay fenced if persistence failed; cancellation can be retried.
            if self.call(&call.id).await?.is_none() {
                self.live().stopping_calls.remove(&call.id);
            }
            settled
        }))
        .await;
        results.into_iter().collect()
    }

    /// Repair and reload only retry admission; they never grant approval.
    pub async fn retry_configuration_blocked(&self, conversation_id: Option<&str>) -> Result<()> {
        let key = conversation_id.map(str::to_owned);
        let ids = self
            .unit(move |unit| {
                let mut ids = Vec::new();
                for mut call in store::tool_calls::list_all(unit.db)? {
                    let blocked = call.state == ToolCallState::AwaitingInput
                        && serde_json::to_value(&call.interaction)?["kind"]
                            == "configuration_blocked";
                    if !blocked
                        || key.as_ref().is_some_and(|id| *id != call.conversation_id)
                        || unit.is_call_stopping(&call.id)
                    {
                        continue;
                    }
                    call.state = ToolCallState::Ready;
                    call.execution_claim = None;
                    call.interaction = None;
                    unit.update_call(&mut call)?;
                    ids.push(call.id);
                }
                Ok(ids)
            })
            .await?;
        self.start_calls(&ids).await
    }

    /// Settles or restarts the rows a crash or restart left.
    pub(crate) async fn recover_calls(&self, conversation_id: Option<&str>) -> Result<()> {
        let key = conversation_id.map(str::to_owned);
        let calls = self
            .read_db(move |db| match &key {
                Some(id) => store::tool_calls::list(db, id),
                None => store::tool_calls::list_all(db),
            })
            .await?;
        let mut ids = Vec::new();
        for mut call in calls {
            let replay_safe = self.ports().host.is_replay_safe(&call.tool_name);
            let claim = call.execution_claim.clone();
            if self.was_stopped(&call).await? {
                let unknown = call.state == ToolCallState::Running && !replay_safe;
                let (outcome, content) = if unknown {
                    (
                        "indeterminate",
                        "Execution was interrupted; its external effect is unknown.",
                    )
                } else {
                    ("cancelled", crate::scheduler::STOPPED_CALL_TEXT)
                };
                self.settle(&call, outcome, json!({ "content": content }), claim)
                    .await?;
                continue;
            }
            if is_waiting(call.state) {
                let interaction = serde_json::to_value(&call.interaction)?;
                if interaction["resolution"].is_object()
                    && let Some(request) = interaction["resolutionRequestId"].as_str()
                {
                    let params = serde_json::from_value(json!({
                        "toolCallId": call.id,
                        "resolutionRequestId": request,
                        "resolution": interaction["resolution"],
                    }))?;
                    self.resolve_interaction(params).await?;
                } else if call.state == ToolCallState::AwaitingApproval
                    || interaction["kind"] == "configuration_blocked"
                {
                    call.state = ToolCallState::Ready;
                    call.interaction = None;
                    ids.push(call.id.clone());
                    self.unit(move |unit| unit.update_call(&mut call)).await?;
                }
                continue;
            }
            if call.state == ToolCallState::Running {
                if !replay_safe {
                    let content = "Execution was interrupted; its external effect is unknown.";
                    self.settle(&call, "indeterminate", json!({ "content": content }), claim)
                        .await?;
                    continue;
                }
                call.state = ToolCallState::Ready;
                call.execution_claim = None;
                ids.push(call.id.clone());
                self.unit(move |unit| unit.update_call(&mut call)).await?;
                continue;
            }
            ids.push(call.id);
        }
        self.start_calls(&ids).await
    }

    /// Whether the execution that requested the call was stopped before it settled.
    async fn was_stopped(&self, call: &ToolCall) -> Result<bool> {
        let Some(source) = call.assistant_event_id.clone() else {
            return Ok(false);
        };
        let conversation_id = call.conversation_id.clone();
        self.read_db(move |db| {
            let Some(source) = store::events::get(db, &source)? else {
                return Ok(false);
            };
            for event in store::events::since(db, &conversation_id, source.sequence)? {
                if let Some((transition, _)) = event.execution_state()
                    && !matches!(transition, "started" | "retrying" | "waiting")
                {
                    return Ok(transition == "cancelled");
                }
            }
            Ok(false)
        })
        .await
    }

    /// Fences workers until raw deletion is finished; damaged history is not settled.
    pub(crate) async fn discard_calls(
        &self,
        ids: &[String],
        remove: impl Future<Output = Result<()>>,
    ) -> Result<()> {
        let done: Vec<_> = {
            let mut live = self.live();
            ids.iter()
                .filter_map(|id| {
                    live.stopping_calls.insert(id.clone());
                    live.workers.get(id).map(|worker| {
                        worker.cancel.cancel(Reason::Discard);
                        worker.done.clone()
                    })
                })
                .collect()
        };
        for mut done in done {
            let _ = done.changed().await;
        }
        let removed = remove.await;
        let mut live = self.live();
        for id in ids {
            live.stopping_calls.remove(id);
            live.captures.remove(id);
            live.presented.remove(id);
            live.started.remove(id);
        }
        removed
    }
}
