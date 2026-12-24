//! One model request: capture the configuration, project the context and stream.

use crate::engine::Engine;
use crate::event::Event;
use crate::live::{ActiveRequest, Cancel};
use crate::ports::{
    ModelRequest, ResolvedModel, RequestInput, StreamEvent, StreamSink, ToolSpec,
};
use crate::runner::Halt;
use crate::context::ProjectionOptions;
use nerve_contracts::{
    CacheWarmingMode, ConversationConfig, LiveDelta, ModelSelection, ThinkingLevel,
};
use serde_json::Value;
use std::collections::HashMap;
use tokio_util::sync::CancellationToken;

/// A captured request configuration with its resolved model.
pub(crate) struct Prepared {
    pub capture_id: String,
    pub is_current: crate::ports::IsCurrent,
    pub resolved: ResolvedModel,
    pub model: ModelSelection,
    pub reasoning: Option<String>,
    pub system_prompt: String,
    pub tools: Vec<ToolSpec>,
}

/// Why a prepared request did not produce a message.
pub(crate) enum TurnError {
    /// The configuration changed during preparation; prepare again.
    Stale,
    Halt(Halt),
}

impl From<crate::error::Error> for TurnError {
    fn from(error: crate::error::Error) -> Self {
        TurnError::Halt(error.into())
    }
}

impl From<Halt> for TurnError {
    fn from(halt: Halt) -> Self {
        TurnError::Halt(halt)
    }
}

impl Engine {
    /// The definitions of the engine's own tools.
    pub(crate) fn core_tool_specs(&self) -> Vec<ToolSpec> {
        crate::tool_calls::CORE_TOOLS
            .iter()
            .filter_map(|name| self.ports().catalog.definition(name))
            .collect()
    }

    pub(crate) async fn prepare_request(
        &self,
        input: RequestInput,
        cancel: &CancellationToken,
    ) -> Result<Prepared, Halt> {
        let ports = self.ports();
        loop {
            if cancel.is_cancelled() {
                return Err(Halt::Cancelled);
            }
            let capture = ports
                .configuration
                .capture_request(input.clone(), cancel.clone())
                .await?;
            let resolved = ports.models.resolve(&capture.model).await;
            let resolved = match resolved {
                Ok(resolved) if !cancel.is_cancelled() && (capture.is_current)() => resolved,
                other => {
                    ports.configuration.release(&capture.id);
                    other?;
                    continue;
                }
            };
            // Duplicate names: the last wins, in order of first appearance.
            let mut tools: Vec<ToolSpec> = Vec::new();
            let mut positions = HashMap::new();
            for tool in capture.tools {
                match positions.get(&tool.name) {
                    Some(&at) => tools[at] = tool,
                    None => {
                        positions.insert(tool.name.clone(), tools.len());
                        tools.push(tool);
                    }
                }
            }
            let reasoning = match capture.reasoning_level {
                ThinkingLevel::Off => None,
                level => serde_json::to_value(level)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_owned)),
            };
            return Ok(Prepared {
                capture_id: capture.id,
                is_current: capture.is_current,
                resolved,
                model: capture.model,
                reasoning,
                system_prompt: capture.system_prompt,
                tools,
            });
        }
    }

    /// Streams one response. A manual retry repeats the same request.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn run_prepared(
        &self,
        id: &str,
        turn_id: &str,
        path: &[Event],
        mut options: ProjectionOptions,
        cache_warming: CacheWarmingMode,
        prepared: &Prepared,
        cancel: &Cancel,
    ) -> Result<Value, TurnError> {
        let ports = self.ports();
        self.load_projection(path, &mut options)
            .await
            .map_err(Halt::from)?;
        let messages =
            crate::context::build_model_messages(path, &options).map_err(Halt::from)?;
        let messages = ports
            .models
            .prepare_images(messages, &prepared.resolved.model)
            .await
            .map_err(Halt::from)?;
        // Projection and images can await: fence once; manual retries reuse the request.
        if !(prepared.is_current)() {
            return Err(TurnError::Stale);
        }
        let request = ModelRequest {
            resolved: prepared.resolved.clone(),
            system_prompt: prepared.system_prompt.clone(),
            messages,
            tools: prepared.tools.clone(),
            reasoning: prepared.reasoning.clone(),
            session_id: Some(id.to_owned()),
            max_tokens: None,
            disable_continuation: false,
        };
        loop {
            if cancel.is_cancelled() {
                return Err(Halt::Cancelled.into());
            }
            let token = CancellationToken::new();
            self.live().requests.insert(
                id.to_owned(),
                ActiveRequest {
                    token: token.clone(),
                    manual_retry: false,
                },
            );
            // A refresh must never overlap a real request of the same conversation.
            self.cancel_warming(id);
            let sink = self.live_sink(id, turn_id, token.clone());
            let signal = cancel.token.child_token();
            let result = tokio::select! {
                biased;
                () = cancel.token.cancelled() => None,
                () = token.cancelled() => None,
                result = ports.models.stream(request.clone(), sink, signal.clone()) => {
                    Some(result)
                }
            };
            signal.cancel();
            let manual = self
                .live()
                .requests
                .remove(id)
                .is_some_and(|active| active.manual_retry);
            // Stop wins over a manual retry.
            if cancel.is_cancelled() {
                return Err(Halt::Cancelled.into());
            }
            match result {
                Some(Ok(completion)) => {
                    self.record_warming(
                        id,
                        cache_warming,
                        &prepared.model,
                        &request,
                        &completion.message,
                    );
                    let mut message = completion.message;
                    if completion.context_overflow {
                        message["contextOverflow"] = true.into();
                    }
                    return Ok(message);
                }
                Some(Err(error)) if !manual => return Err(Halt::from(error).into()),
                _ => self.send_live(
                    id,
                    self.live_epoch(id),
                    LiveDelta::AssistantReset {
                        turn_id: turn_id.to_owned(),
                    },
                ),
            }
        }
    }

    /// Forwards deltas as live output until the request is replaced or the execution ends.
    fn live_sink(&self, id: &str, turn_id: &str, replaced: CancellationToken) -> StreamSink {
        let engine = self.clone();
        let id = id.to_owned();
        let turn_id = turn_id.to_owned();
        let epoch = self.live_epoch(&id);
        let mut drafts = HashMap::<u64, String>::new();
        Box::new(move |event| {
            if replaced.is_cancelled() {
                return;
            }
            let turn_id = turn_id.clone();
            let delta = match event {
                StreamEvent::TextDelta {
                    content_index,
                    delta,
                } => LiveDelta::AssistantText {
                    turn_id,
                    content_index,
                    delta,
                },
                StreamEvent::ThinkingDelta {
                    content_index,
                    delta,
                } => LiveDelta::AssistantThinking {
                    turn_id,
                    content_index,
                    delta,
                },
                StreamEvent::ToolCallDelta {
                    content_index,
                    delta,
                    id: provider_call_id,
                    name,
                } => {
                    let draft = drafts.entry(content_index).or_default();
                    draft.push_str(&delta);
                    LiveDelta::ToolCallArguments {
                        turn_id,
                        content_index,
                        provider_call_id,
                        name,
                        partial_args_text: draft.clone(),
                    }
                }
            };
            engine.send_live(&id, epoch, delta);
        })
    }

    /// Sends the current request again. Does nothing without one: it may finish just as
    /// the user asks.
    pub fn retry_response(&self, id: &str) {
        let mut live = self.live();
        let running = live
            .slots
            .get(id)
            .is_some_and(|slot| !slot.cancel.is_cancelled());
        if let Some(active) = live.requests.get_mut(id)
            && running
            && !active.manual_retry
        {
            active.manual_retry = true;
            active.token.cancel();
        }
    }
}

/// The configuration a request input is built from.
pub(crate) fn request_input(
    conversation: &nerve_contracts::Conversation,
    config: ConversationConfig,
    project_dir: String,
    core_tools: Vec<ToolSpec>,
) -> RequestInput {
    RequestInput {
        conversation: crate::ports::ConversationRef {
            id: Some(conversation.id.clone()),
            project_id: conversation.project_id.clone(),
            parent_conversation_id: conversation.parent_conversation_id.clone(),
        },
        config,
        project_dir,
        core_tools,
    }
}
