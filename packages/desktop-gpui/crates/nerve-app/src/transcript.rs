//! The conversation transcript model: stored events on the head path plus live
//! drafts, turned into display items. Pure data, no GPUI.

use std::collections::{BTreeMap, HashMap};

use nerve_client::contracts::{
    ConversationEvent, ConversationEventAssistantMessagePayloadContentItem as Block,
    ConversationEventAssistantMessagePayloadStopReason as StopReason,
    ConversationEventToolCallResponsePayloadOutcome as Outcome, LiveDelta, ToolCallState,
};
use serde_json::Value;

/// One rendered row of the transcript.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    User {
        text: String,
    },
    Text {
        text: String,
        streaming: bool,
    },
    Thinking {
        text: String,
        streaming: bool,
    },
    Tool {
        name: String,
        summary: String,
        status: ToolStatus,
    },
    Notice {
        text: String,
        error: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStatus {
    /// Arguments are still streaming in.
    Drafting,
    Pending,
    AwaitingApproval,
    AwaitingInput,
    Running,
    Completed,
    Failed,
    Denied,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
enum Draft {
    Text(String),
    Thinking(String),
    Tool { name: String, args: String },
}

/// The context a conversation's latest response used.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextTokens {
    pub tokens: u64,
    pub provider: String,
    pub model_id: String,
}

/// Events on the head path, oldest first, plus everything live.
#[derive(Default)]
pub struct Transcript {
    events: Vec<ConversationEvent>,
    head: Option<String>,
    /// Live blocks keyed by (turn, content index).
    drafts: BTreeMap<(String, u64), Draft>,
    /// Turns whose stored message has arrived; late deltas for them are ignored.
    settled_turns: Vec<String>,
    /// Tool call state by provider call id (from the snapshot and notices).
    tool_states: HashMap<String, ToolCallState>,
    /// `tool_call_id` → provider call id, to apply removals.
    tool_ids: HashMap<String, String>,
    pub activity: Option<String>,
}

impl Transcript {
    /// `history` is newest first, as `conversation.getHistory` returns it.
    pub fn new(mut history: Vec<ConversationEvent>, head: Option<String>) -> Self {
        history.reverse();
        Self {
            events: history,
            head,
            ..Self::default()
        }
    }

    pub fn head(&self) -> Option<&str> {
        self.head.as_deref()
    }

    /// Prompt tokens of the latest response (input plus cache reads and
    /// writes) and the model that produced it: the context in use. `None`
    /// before any response or right after a compaction, until the next one.
    pub fn context_tokens(&self) -> Option<ContextTokens> {
        self.events.iter().rev().find_map(|event| match event {
            ConversationEvent::AssistantMessage { payload, .. } => Some(Some(ContextTokens {
                tokens: (payload.usage.input + payload.usage.cache_read + payload.usage.cache_write)
                    as u64,
                provider: payload.provider.clone(),
                model_id: payload.model.clone(),
            })),
            ConversationEvent::Compaction { .. } => Some(None),
            _ => None,
        })?
    }

    /// Appends a stored event when it extends the head path. Returns false for
    /// events on another branch (or duplicates), which the caller ignores.
    pub fn append(&mut self, event: ConversationEvent) -> bool {
        let (id, previous, turn) = identity(&event);
        if previous.as_deref() != self.head.as_deref() {
            return false;
        }
        if let ConversationEvent::AssistantMessage { .. } = &event {
            // The stored message replaces the turn's drafts, tool calls included
            // (their status then comes from tool states and responses).
            if let Some(turn) = &turn {
                self.drafts.retain(|(t, _), _| t != turn);
                self.settled_turns.push(turn.clone());
            }
        }
        if let ConversationEvent::SystemEvent { .. } = &event
            && is_terminal_execution(&event)
        {
            self.drafts.clear();
            self.activity = None;
        }
        if let ConversationEvent::ToolCallResponse { payload, .. } = &event
            && let Some(provider) = &payload.provider_call_id
        {
            self.tool_states.remove(provider);
        }
        self.head = Some(id);
        self.events.push(event);
        true
    }

    pub fn apply_live(&mut self, delta: LiveDelta) {
        match delta {
            LiveDelta::AssistantReset { turn_id } => {
                self.drafts.retain(|(turn, _), _| *turn != turn_id);
            }
            LiveDelta::AssistantText {
                content_index,
                delta,
                turn_id,
            } => {
                if self.settled_turns.contains(&turn_id) {
                    return;
                }
                match self
                    .drafts
                    .entry((turn_id, content_index))
                    .or_insert_with(|| Draft::Text(String::new()))
                {
                    Draft::Text(text) => text.push_str(&delta),
                    other => *other = Draft::Text(delta),
                }
            }
            LiveDelta::AssistantThinking {
                content_index,
                delta,
                turn_id,
            } => {
                if self.settled_turns.contains(&turn_id) {
                    return;
                }
                match self
                    .drafts
                    .entry((turn_id, content_index))
                    .or_insert_with(|| Draft::Thinking(String::new()))
                {
                    Draft::Thinking(text) => text.push_str(&delta),
                    other => *other = Draft::Thinking(delta),
                }
            }
            LiveDelta::ToolCallArguments {
                content_index,
                name,
                partial_args_text,
                turn_id,
                ..
            } => {
                if self.settled_turns.contains(&turn_id) {
                    return;
                }
                self.drafts.insert(
                    (turn_id, content_index),
                    Draft::Tool {
                        name,
                        args: partial_args_text,
                    },
                );
            }
            LiveDelta::ExecutionActivity { activity } => self.activity = Some(activity),
            LiveDelta::ToolProgress { .. } => {}
        }
    }

    pub fn set_tool_state(
        &mut self,
        tool_call_id: String,
        provider_call_id: Option<String>,
        state: ToolCallState,
    ) {
        let key = provider_call_id.unwrap_or_else(|| tool_call_id.clone());
        self.tool_ids.insert(tool_call_id, key.clone());
        self.tool_states.insert(key, state);
    }

    pub fn remove_tool_state(&mut self, tool_call_id: &str) {
        if let Some(key) = self.tool_ids.remove(tool_call_id) {
            self.tool_states.remove(&key);
        }
    }

    /// Clears live state (on a terminal execution state or a reconnect).
    pub fn clear_live(&mut self) {
        self.drafts.clear();
        self.activity = None;
    }

    pub fn items(&self) -> Vec<Item> {
        // Tool results by (assistant event, content index) and by provider call id.
        let mut outcomes: HashMap<(String, u64), Outcome> = HashMap::new();
        let mut outcomes_by_call: HashMap<String, Outcome> = HashMap::new();
        let mut previews: HashMap<String, String> = HashMap::new();
        for event in &self.events {
            if let ConversationEvent::ToolCallResponse { payload, .. } = event {
                if let (Some(assistant), Some(index)) =
                    (&payload.assistant_event_id, payload.content_index)
                {
                    outcomes.insert((assistant.clone(), index), payload.outcome);
                }
                if let Some(call) = &payload.provider_call_id {
                    outcomes_by_call.insert(call.clone(), payload.outcome);
                    if let Some(preview) = preview_text(&payload.user_projection.args_preview) {
                        previews.insert(call.clone(), preview);
                    }
                }
            }
        }

        let mut items = Vec::new();
        for event in &self.events {
            match event {
                ConversationEvent::UserMessage { payload, .. } => items.push(Item::User {
                    text: payload.text.clone(),
                }),
                ConversationEvent::AssistantMessage { id, payload, .. } => {
                    for (index, block) in payload.content.iter().enumerate() {
                        match block {
                            Block::Text { text } if !text.trim().is_empty() => {
                                items.push(Item::Text {
                                    text: text.clone(),
                                    streaming: false,
                                })
                            }
                            Block::Thinking { thinking, redacted }
                                if !thinking.trim().is_empty() && redacted != &Some(true) =>
                            {
                                items.push(Item::Thinking {
                                    text: thinking.clone(),
                                    streaming: false,
                                })
                            }
                            Block::ToolCall {
                                id: call_id,
                                name,
                                arguments,
                                ..
                            } => {
                                let outcome = outcomes
                                    .get(&(id.clone(), index as u64))
                                    .or_else(|| outcomes_by_call.get(call_id));
                                let status = match outcome {
                                    Some(outcome) => outcome_status(*outcome),
                                    None => self
                                        .tool_states
                                        .get(call_id)
                                        .map(state_status)
                                        .unwrap_or(ToolStatus::Pending),
                                };
                                let summary = previews
                                    .get(call_id)
                                    .cloned()
                                    .unwrap_or_else(|| summarize_arguments(arguments));
                                items.push(Item::Tool {
                                    name: name.clone(),
                                    summary,
                                    status,
                                });
                            }
                            _ => {}
                        }
                    }
                    if let Some(error) = &payload.error_message {
                        items.push(Item::Notice {
                            text: error.clone(),
                            error: true,
                        });
                    } else if payload.stop_reason == StopReason::Error {
                        items.push(Item::Notice {
                            text: "The model returned an error.".into(),
                            error: true,
                        });
                    }
                }
                ConversationEvent::SystemEvent { .. } => {
                    if let Some(message) = execution_failure(event) {
                        items.push(Item::Notice {
                            text: message,
                            error: true,
                        });
                    }
                }
                ConversationEvent::Compaction { .. } => items.push(Item::Notice {
                    text: "Earlier messages were summarized.".into(),
                    error: false,
                }),
                ConversationEvent::ToolCallResponse { .. } => {}
            }
        }

        for draft in self.drafts.values() {
            match draft {
                Draft::Text(text) if !text.is_empty() => items.push(Item::Text {
                    text: text.clone(),
                    streaming: true,
                }),
                Draft::Thinking(text) if !text.is_empty() => items.push(Item::Thinking {
                    text: text.clone(),
                    streaming: true,
                }),
                Draft::Tool { name, args } => items.push(Item::Tool {
                    name: name.clone(),
                    summary: summarize_partial_args(args),
                    status: ToolStatus::Drafting,
                }),
                _ => {}
            }
        }
        items
    }
}

fn identity(event: &ConversationEvent) -> (String, Option<String>, Option<String>) {
    match event {
        ConversationEvent::UserMessage {
            id,
            previous_event_id,
            turn_id,
            ..
        }
        | ConversationEvent::AssistantMessage {
            id,
            previous_event_id,
            turn_id,
            ..
        }
        | ConversationEvent::SystemEvent {
            id,
            previous_event_id,
            turn_id,
            ..
        }
        | ConversationEvent::Compaction {
            id,
            previous_event_id,
            turn_id,
            ..
        }
        | ConversationEvent::ToolCallResponse {
            id,
            previous_event_id,
            turn_id,
            ..
        } => (id.clone(), previous_event_id.clone(), turn_id.clone()),
    }
}

/// The payload of a system event as JSON; the generated payload type is an
/// untagged union, so the few fields we read are taken from JSON.
fn system_payload(event: &ConversationEvent) -> Option<Value> {
    match event {
        ConversationEvent::SystemEvent { payload, .. } => serde_json::to_value(payload).ok(),
        _ => None,
    }
}

fn is_terminal_execution(event: &ConversationEvent) -> bool {
    system_payload(event).is_some_and(|p| {
        p["subtype"] == "execution_state"
            && matches!(
                p["transition"].as_str(),
                Some("completed" | "failed" | "cancelled" | "interrupted")
            )
    })
}

fn execution_failure(event: &ConversationEvent) -> Option<String> {
    let p = system_payload(event)?;
    if p["subtype"] != "execution_state" || p["transition"] != "failed" {
        return None;
    }
    Some(
        p["failure"]["message"]
            .as_str()
            .unwrap_or("The run failed.")
            .to_string(),
    )
}

fn outcome_status(outcome: Outcome) -> ToolStatus {
    match outcome {
        Outcome::Completed => ToolStatus::Completed,
        Outcome::Failed | Outcome::Indeterminate => ToolStatus::Failed,
        Outcome::Denied => ToolStatus::Denied,
        Outcome::Cancelled => ToolStatus::Cancelled,
    }
}

fn state_status(state: &ToolCallState) -> ToolStatus {
    match state {
        ToolCallState::Supervising | ToolCallState::Ready => ToolStatus::Pending,
        ToolCallState::AwaitingApproval => ToolStatus::AwaitingApproval,
        ToolCallState::AwaitingInput => ToolStatus::AwaitingInput,
        ToolCallState::Running => ToolStatus::Running,
    }
}

fn preview_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.trim().is_empty() => Some(one_line(s)),
        _ => None,
    }
}

/// A one-line argument summary: the first string argument, else compact JSON.
pub fn summarize_arguments(arguments: &serde_json::Map<String, Value>) -> String {
    for key in [
        "command", "path", "pattern", "url", "query", "code", "prompt",
    ] {
        if let Some(Value::String(s)) = arguments.get(key) {
            return one_line(s);
        }
    }
    arguments
        .values()
        .find_map(|v| v.as_str().map(one_line))
        .unwrap_or_else(|| one_line(&Value::Object(arguments.clone()).to_string()))
}

fn summarize_partial_args(text: &str) -> String {
    match serde_json::from_str::<serde_json::Map<String, Value>>(text) {
        Ok(map) => summarize_arguments(&map),
        Err(_) => one_line(text),
    }
}

fn one_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    let mut out: String = line.chars().take(160).collect();
    if line.chars().count() > 160 || text.trim().lines().count() > 1 {
        out.push('…');
    }
    out
}

#[cfg(test)]
#[path = "tests/transcript.rs"]
mod tests;
