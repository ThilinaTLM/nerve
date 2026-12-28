//! One stored history entry.
//!
//! The payload stays JSON: providers need the members and the key order they sent, which the
//! typed contracts would drop. [`Event::validate`] checks it against those types.

use nerve_contracts::{ConversationEvent, ConversationEventType, LlmRepresentation};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub conversation_id: String,
    pub sequence: u64,
    pub previous_event_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: ConversationEventType,
    pub llm_representation: LlmRepresentation,
    pub turn_id: Option<String>,
    pub input_id: Option<String>,
    pub payload: Value,
    pub created_at: String,
}

impl Event {
    /// Fails like Zod does on a row another version or a damaged disk left behind.
    pub fn validate(&self) -> serde_json::Result<()> {
        serde_json::from_value::<ConversationEvent>(serde_json::to_value(self)?).map(drop)
    }

    /// A payload member that is a string.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.payload.get(key).and_then(Value::as_str)
    }

    /// The transition and the execution of an `execution_state` event. A `started` event
    /// names itself.
    pub fn execution_state(&self) -> Option<(&str, &str)> {
        if self.kind != ConversationEventType::SystemEvent
            || self.text("subtype") != Some("execution_state")
        {
            return None;
        }
        let transition = self.text("transition")?;
        let execution = if transition == "started" {
            &self.id
        } else {
            self.text("executionId")?
        };
        Some((transition, execution))
    }

    /// Its JSON, without a copy of the payload.
    pub fn into_json(mut self) -> serde_json::Result<Value> {
        let payload = self.payload.take();
        let mut json = serde_json::to_value(self)?;
        json["payload"] = payload;
        Ok(json)
    }

    /// The copy sent to clients: without the agent projection and provider signatures.
    pub fn transferred(mut self) -> Event {
        match self.kind {
            ConversationEventType::ToolCallResponse => {
                if let Value::Object(payload) = &mut self.payload {
                    payload.shift_remove("agentProjection");
                }
            }
            ConversationEventType::AssistantMessage => {
                let content = self
                    .payload
                    .get_mut("content")
                    .and_then(Value::as_array_mut);
                for block in content.into_iter().flatten() {
                    if let Value::Object(block) = block {
                        strip_signatures(block);
                    }
                }
            }
            _ => {}
        }
        self
    }
}

fn strip_signatures(block: &mut Map<String, Value>) {
    for key in ["textSignature", "thinkingSignature", "thoughtSignature"] {
        block.shift_remove(key);
    }
}
