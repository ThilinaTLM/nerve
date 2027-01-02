//! The run loop of one execution, and compaction at its boundaries.

use crate::change::Change;
use crate::context::{ProjectionOptions, clearing_policy, estimate_path_usage};
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::event::Event;
use crate::inputs::Boundary;
use crate::live::{Cancel, Reason};
use crate::ports::PortError;
use crate::scheduler::ended_by_user;
use crate::store;
use crate::turn::{Prepared, TurnError, request_input};
use crate::unit::Unit;
use nerve_contracts::{
    AssistantMessagePayload, CompactionOperationReason, ConversationEventType, LlmRepresentation,
    ModelSelection,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::Duration;

/// Why the loop ends early.
pub(crate) enum Halt {
    Cancelled,
    Failed(String),
}

impl From<Error> for Halt {
    fn from(error: Error) -> Self {
        Halt::Failed(error.message)
    }
}

impl From<PortError> for Halt {
    fn from(error: PortError) -> Self {
        Halt::Failed(error.message)
    }
}

/// What a boundary did before the model request.
enum Delivered {
    Inputs,
    /// The model that summarized.
    Compacted(ModelSelection),
    /// Inputs ahead of a queued compaction, which waits until a step has answered them.
    AheadOfCompaction,
}

/// How a loop that did not fail ended.
enum Ended {
    Completed,
    /// Paused: the execution stays open.
    Waiting,
}

async fn abortable<T>(cancel: &Cancel, work: impl Future<Output = T>) -> Result<T, Halt> {
    tokio::select! {
        biased;
        () = cancel.token.cancelled() => Err(Halt::Cancelled),
        value = work => Ok(value),
    }
}

impl Engine {
    /// A job of a run: it does nothing once the run is cancelled.
    async fn guarded<T: Send + 'static>(
        &self,
        cancel: &Cancel,
        work: impl FnOnce(&mut Unit<'_>) -> Result<T> + Send + 'static,
    ) -> Result<T, Halt> {
        let cancel = cancel.clone();
        self.unit(move |unit| {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            work(unit).map(Some)
        })
        .await?
        .ok_or(Halt::Cancelled)
    }

    async fn selected_path(&self, id: &str) -> Result<Vec<Event>> {
        let id = id.to_owned();
        self.read_db(move |db| store::events::path(db, &id)).await
    }

    pub(crate) async fn run(
        &self,
        id: &str,
        cancel: &Cancel,
        existing: Option<String>,
    ) -> Result<()> {
        if cancel.is_cancelled() {
            return Ok(());
        }
        // Whether the input that starts the execution still has to be delivered.
        let mut undelivered = false;
        let execution = match existing {
            Some(execution) => execution,
            None => {
                let key = id.to_owned();
                // Like the reference, one step: no reader sees a started execution
                // without its input, unless a queued compaction comes between.
                let start = move |unit: &mut Unit<'_>| {
                    let execution = unit.start_execution(&key)?;
                    if unit.engine.pending_compaction(&key).is_some() {
                        return Ok((execution, true));
                    }
                    let boundary = Boundary::ExecutionStart {
                        execution_id: execution.clone(),
                    };
                    unit.deliver(&key, &boundary, None)?;
                    unit.refresh(&key, true);
                    Ok((execution, false))
                };
                match self.guarded(cancel, start).await {
                    Ok((execution, pending)) => {
                        undelivered = pending;
                        execution
                    }
                    Err(Halt::Cancelled) => return Ok(()),
                    Err(Halt::Failed(message)) => return Err(Error::internal(message)),
                }
            }
        };
        let ended = self.run_loop(id, cancel, &execution, undelivered).await;
        let shutdown = || matches!(cancel.reason(), Some(Reason::Shutdown | Reason::Discard));
        let (transition, failure) = match ended {
            Ok(Ended::Waiting) => return Ok(()),
            Ok(Ended::Completed) => ("completed", None),
            Err(_) if shutdown() => return Ok(()),
            Err(_) if cancel.is_cancelled() => ("cancelled", None),
            Err(Halt::Cancelled) => ("cancelled", None),
            Err(Halt::Failed(message)) => ("failed", Some(message)),
        };
        let key = id.to_owned();
        self.unit(move |unit| {
            // Stop and force push record the outcome themselves before they abort.
            if unit.open_execution_id(&key)?.as_deref() != Some(execution.as_str()) {
                return Ok(());
            }
            let details = match failure {
                Some(message) => json!({ "failure": { "message": message } }),
                None => Value::Null,
            };
            unit.transition(&key, transition, &execution, details)?;
            Ok(())
        })
        .await
    }

    async fn run_loop(
        &self,
        id: &str,
        cancel: &Cancel,
        execution: &str,
        undelivered: bool,
    ) -> Result<Ended, Halt> {
        let ports = self.ports();
        let mut start = None;
        let key = id.to_owned();
        let child = self
            .read_db(move |db| store::conversations::parent_id(db, &key))
            .await?
            .is_some();
        if undelivered {
            let boundary = Boundary::ExecutionStart {
                execution_id: execution.to_owned(),
            };
            start = Some(
                self.deliver_at_boundary(id, cancel, boundary, execution)
                    .await?,
            );
        }
        loop {
            // Held for one turn and not while the turn waits for the user. Taken before the
            // pause check, so that a pause also stops a run that was waiting here.
            let slot = if child {
                None
            } else {
                abortable(cancel, self.model_runs().acquire_owned())
                    .await?
                    .ok()
            };
            // Pause blocks further automatic turns without discarding the last response.
            let key = id.to_owned();
            let open = execution.to_owned();
            let paused = self
                .guarded(cancel, move |unit| {
                    let paused = store::conversations::get(unit.db, &key)?
                        .is_some_and(|conversation| conversation.paused);
                    if paused {
                        unit.transition(&key, "waiting", &open, Value::Null)?;
                    }
                    Ok(paused)
                })
                .await?;
            if paused {
                return Ok(Ended::Waiting);
            }
            let boundary = Boundary::Turn {
                execution_id: Some(execution.to_owned()),
            };
            let compacted = match start.take() {
                // The first step answers these; another boundary now would compact first.
                Some(Delivered::AheadOfCompaction) => None,
                start => match (
                    self.deliver_at_boundary(id, cancel, boundary, execution)
                        .await?,
                    start,
                ) {
                    (Delivered::Compacted(model), _) | (_, Some(Delivered::Compacted(model))) => {
                        Some(model)
                    }
                    _ => None,
                },
            };
            let turn_id = self.new_id("turn");
            let (message, advertised, capture_id) = self
                .request_turn(id, cancel, execution, &turn_id, compacted)
                .await?;
            let stored = self
                .store_turn(
                    id,
                    cancel,
                    &turn_id,
                    message,
                    advertised,
                    capture_id.clone(),
                )
                .await;
            let turn = async {
                let (sequence, calls) = stored?;
                abortable(cancel, self.start_calls(&calls)).await??;
                drop(slot);
                abortable(cancel, self.wait_for_turn(id, &turn_id)).await??;
                let key = id.to_owned();
                let open = execution.to_owned();
                let turn = turn_id.clone();
                let empty = calls.is_empty();
                self.guarded(cancel, move |unit| {
                    // A rejected plan or a dismissed question ends the run instead of letting
                    // the agent go on.
                    let responses: Vec<Event> = store::events::since(unit.db, &key, sequence)?
                        .into_iter()
                        .filter(|event| event.turn_id.as_deref() == Some(&turn))
                        .collect();
                    if ended_by_user(&responses) {
                        return Ok(true);
                    }
                    let boundary = Boundary::Turn {
                        execution_id: Some(open),
                    };
                    Ok(empty && !unit.has_deliverable(&key, &boundary)?)
                })
                .await
            };
            let finished = turn.await;
            ports.configuration.release(&capture_id);
            if finished? {
                return Ok(Ended::Completed);
            }
        }
    }

    /// Stores the response with its tool rows. Returns its sequence and the call ids.
    async fn store_turn(
        &self,
        id: &str,
        cancel: &Cancel,
        turn_id: &str,
        message: Value,
        advertised: BTreeSet<String>,
        capture_id: String,
    ) -> Result<(u64, Vec<String>), Halt> {
        // Parsing drops members the schema does not have and orders the rest like it.
        let payload: AssistantMessagePayload =
            serde_json::from_value(message).map_err(Error::from)?;
        let payload = serde_json::to_value(payload).map_err(Error::from)?;
        let key = id.to_owned();
        let turn = turn_id.to_owned();
        self.guarded(cancel, move |unit| {
            let event = unit.append_event(
                &key,
                ConversationEventType::AssistantMessage,
                LlmRepresentation::Assistant,
                Some(turn.clone()),
                None,
                payload,
            )?;
            let calls =
                unit.create_calls(&key, &turn, &event, Some(&capture_id), Some(&advertised))?;
            unit.refresh(&key, true);
            let sequence = event.sequence;
            unit.emit(Change::EventAppended {
                conversation_id: key,
                event,
            })?;
            for call in &calls {
                unit.emit_tool_call(call)?;
            }
            Ok((sequence, calls.into_iter().map(|call| call.id).collect()))
        })
        .await
    }

    /// Prepares and streams until there is a response: retries, stale captures and
    /// compaction. Configuration belongs to an attempt, not to the turn.
    async fn request_turn(
        &self,
        id: &str,
        cancel: &Cancel,
        execution: &str,
        turn_id: &str,
        mut compacted_model: Option<ModelSelection>,
    ) -> Result<(Value, BTreeSet<String>, String), Halt> {
        let ports = self.ports();
        let retry = abortable(cancel, ports.configuration.capture_retry(id)).await??;
        let max_attempts = if retry.enabled {
            retry.max_retries + 1
        } else {
            1
        };
        let mut attempt = 1;
        let mut overflow_retried = false;
        loop {
            let mut capture_id = None;
            let outcome = self
                .attempt(
                    id,
                    cancel,
                    execution,
                    turn_id,
                    &mut compacted_model,
                    &mut overflow_retried,
                    &mut capture_id,
                )
                .await;
            let error = match outcome {
                Ok(Some((message, advertised))) => {
                    return Ok((message, advertised, capture_id.unwrap_or_default()));
                }
                // Compacted: prepare again without using up an attempt.
                Ok(None) => None,
                Err(error) => Some(error),
            };
            if let Some(capture_id) = &capture_id {
                ports.configuration.release(capture_id);
            }
            if cancel.is_cancelled() {
                return Err(Halt::Cancelled);
            }
            let message = match error {
                None | Some(TurnError::Stale) => continue,
                Some(TurnError::Halt(Halt::Cancelled)) => return Err(Halt::Cancelled),
                Some(TurnError::Halt(Halt::Failed(message))) => message,
            };
            if attempt >= max_attempts || !ports.models.retryable(&message).await {
                return Err(Halt::Failed(message));
            }
            let delay_ms = retry.base_delay_ms.saturating_mul(1 << (attempt - 1));
            let key = id.to_owned();
            let open = execution.to_owned();
            self.guarded(cancel, move |unit| {
                let details = json!({ "retry": {
                    "attempt": attempt,
                    "maxAttempts": max_attempts,
                    "delayMs": delay_ms,
                    "error": message,
                } });
                unit.transition(&key, "retrying", &open, details)?;
                Ok(())
            })
            .await?;
            attempt += 1;
            abortable(cancel, tokio::time::sleep(Duration::from_millis(delay_ms))).await?;
        }
    }

    /// One attempt: `None` after a compaction.
    #[allow(clippy::too_many_arguments)]
    async fn attempt(
        &self,
        id: &str,
        cancel: &Cancel,
        execution: &str,
        turn_id: &str,
        compacted_model: &mut Option<ModelSelection>,
        overflow_retried: &mut bool,
        capture_id: &mut Option<String>,
    ) -> Result<Option<(Value, BTreeSet<String>)>, TurnError> {
        let ports = self.ports();
        let key = id.to_owned();
        let (conversation, context, project) = self
            .read_db(move |db| {
                let conversation = store::conversations::get(db, &key)?;
                let context = store::conversations::context(db, &key)?;
                let project = match &conversation {
                    Some(conversation) => store::projects::get(db, &conversation.project_id)?,
                    None => None,
                };
                Ok((conversation, context, project))
            })
            .await
            .map_err(Halt::from)?;
        let (Some(conversation), Some(context)) = (conversation, context) else {
            return Err(Halt::Failed("Conversation not found".into()).into());
        };
        let config = abortable(cancel, ports.configuration.resolve_config(context))
            .await?
            .map_err(Halt::from)?;
        let project = project.ok_or_else(|| Halt::Failed("Project not found".into()))?;
        let path = self.selected_path(id).await.map_err(Halt::from)?;
        let input = request_input(
            &conversation,
            config,
            project.directory,
            self.core_tool_specs(),
        );
        let prepared: Prepared = self.prepare_request(input, &cancel.token).await?;
        *capture_id = Some(prepared.capture_id.clone());
        let advertised = prepared
            .tools
            .iter()
            .map(|tool| tool.name.clone())
            .collect();
        let settings = abortable(cancel, ports.configuration.capture_compaction(id))
            .await?
            .map_err(Halt::from)?;
        let options = ProjectionOptions {
            clearing: clearing_policy(settings.tool_output_clearing),
            ..ProjectionOptions::default()
        };
        // Not again for the same model right after a compaction.
        let just_compacted = compacted_model.as_ref() == Some(&prepared.model);
        if !just_compacted {
            let tokens = estimate_path_usage(&path, &options).map_err(Halt::from)?;
            if crate::compaction::should_compact(
                tokens,
                &prepared.resolved.model,
                &settings.settings,
            ) {
                *compacted_model = Some(
                    self.run_compaction(
                        id,
                        cancel,
                        CompactionOperationReason::Threshold,
                        Some(execution.to_owned()),
                        None,
                    )
                    .await?,
                );
                return Ok(None);
            }
        }
        *compacted_model = None;
        let mut message = self
            .run_prepared(
                id,
                turn_id,
                &path,
                options,
                settings.cache_warming,
                &prepared,
                cancel,
            )
            .await?;
        let overflow = message
            .as_object_mut()
            .and_then(|message| message.shift_remove("contextOverflow"))
            .is_some()
            // Throttling is not overflow, whatever the provider calls it.
            && !throttled(&message);
        if overflow && !*overflow_retried {
            *overflow_retried = true;
            *compacted_model = Some(
                self.run_compaction(
                    id,
                    cancel,
                    CompactionOperationReason::Overflow,
                    Some(execution.to_owned()),
                    None,
                )
                .await?,
            );
            return Ok(None);
        }
        if matches!(message["stopReason"].as_str(), Some("error" | "aborted")) {
            let text = match message["errorMessage"].as_str() {
                Some(text) => text.to_owned(),
                None => format!(
                    "Provider response {}",
                    message["stopReason"].as_str().unwrap_or_default()
                ),
            };
            return Err(Halt::Failed(text).into());
        }
        Ok(Some((message, advertised)))
    }

    /// Delivers the queue, and runs a queued compaction at its place in it: the inputs
    /// accepted before it get a step of their own first.
    async fn deliver_at_boundary(
        &self,
        id: &str,
        cancel: &Cancel,
        boundary: Boundary,
        execution: &str,
    ) -> Result<Delivered, Halt> {
        let mut delivered = Delivered::Inputs;
        if let Some((_, after)) = self.pending_compaction(id) {
            let key = id.to_owned();
            let split = boundary.clone();
            let ahead = self
                .guarded(cancel, move |unit| {
                    let ahead = unit.deliver(&key, &split, Some(after))?;
                    unit.refresh(&key, true);
                    Ok(ahead)
                })
                .await?;
            if ahead {
                return Ok(Delivered::AheadOfCompaction);
            }
            match self
                .compact_pending(id, cancel, Some(execution.to_owned()))
                .await
            {
                Ok(Some(model)) => delivered = Delivered::Compacted(model),
                Ok(None) => {}
                // A failed manual compaction ends the operation, not the run.
                Err(_) if !cancel.is_cancelled() => {}
                Err(error) => return Err(error),
            }
        }
        let key = id.to_owned();
        self.guarded(cancel, move |unit| {
            unit.deliver(&key, &boundary, None)?;
            unit.refresh(&key, true);
            Ok(())
        })
        .await?;
        Ok(delivered)
    }

    async fn compact_pending(
        &self,
        id: &str,
        cancel: &Cancel,
        execution: Option<String>,
    ) -> Result<Option<ModelSelection>, Halt> {
        let Some((pending, _)) = self.pending_compaction(id) else {
            return Ok(None);
        };
        let key = id.to_owned();
        let head = self
            .read_db(move |db| Ok(store::conversations::require(db, &key)?.head_event_id))
            .await?;
        let Some(operation) = self.begin_compaction(id, &pending.id, execution.clone(), head)
        else {
            return Ok(None);
        };
        self.run_compaction(
            id,
            cancel,
            CompactionOperationReason::Manual,
            execution,
            Some(operation),
        )
        .await
        .map(Some)
        .map_err(Halt::from)
    }

    pub(crate) async fn compact_standalone(&self, id: &str, cancel: &Cancel) -> Result<()> {
        // Errors are on the operation the client watches.
        let _ = self.compact_pending(id, cancel, None).await;
        Ok(())
    }
}

fn throttled(message: &Value) -> bool {
    let error = message["errorMessage"].as_str().unwrap_or_default();
    let error = error.to_ascii_lowercase();
    message["stopReason"] == "error"
        && (error.contains("throttling") || error.contains("service unavailable"))
}
