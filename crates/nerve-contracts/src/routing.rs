//! Which stream an event belongs to, and which subscription a notice needs.

use serde_json::Value;

use crate::{Delivery, EVENTS, EventSpec};

/// The stream of events that belong to no conversation.
pub const WORKSPACE_STREAM: &str = "workspace";
const CONVERSATION_PREFIX: &str = "conv/";

pub fn conversation_stream(conversation_id: &str) -> String {
    format!("{CONVERSATION_PREFIX}{conversation_id}")
}

pub fn parse_conversation_stream(stream: &str) -> Option<&str> {
    stream
        .strip_prefix(CONVERSATION_PREFIX)
        .filter(|id| !id.is_empty())
}

pub fn event_spec(name: &str) -> Option<&'static EventSpec> {
    EVENTS.iter().find(|event| event.name == name)
}

/// The stream a client must subscribe to for this notice: conversation notices
/// without a project scope go only to subscribers of their conversation.
pub fn subscription_stream_for_notice(name: &str, data: &Value) -> Option<String> {
    let spec = event_spec(name)?;
    if spec.delivery != Delivery::Ephemeral
        || !name.starts_with("conversation.")
        || !spec.scope.contains(&"conversationId")
        || spec.scope.contains(&"projectId")
    {
        return None;
    }
    data.get("conversationId")
        .and_then(Value::as_str)
        .map(conversation_stream)
}
