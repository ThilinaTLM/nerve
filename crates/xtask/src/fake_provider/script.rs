//! The script of a fake provider: which request gets which reply.

use serde::Deserialize;
use serde_json::Value;

use super::request::Facts;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    #[serde(default)]
    pub when: When,
    /// How often the rule answers; absent: without limit.
    #[serde(default)]
    pub times: Option<u32>,
    pub respond: Reply,
}

/// Conditions on the content of a request; all of them must hold. Content, not
/// arrival order, decides: titles and classification run beside turns.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct When {
    /// Substring of the model name.
    pub model: Option<String>,
    /// The newest message is from the user and contains this.
    pub last_user: Option<String>,
    /// The newest message is the result of this tool call.
    pub tool_result_for: Option<String>,
    /// The system prompt contains this.
    pub system: Option<String>,
    /// The request body contains this anywhere.
    pub body: Option<String>,
}

impl When {
    pub fn matches(&self, facts: &Facts) -> bool {
        let has = |text: &Option<String>, part: &Option<String>| match part {
            None => true,
            Some(part) => text.as_ref().is_some_and(|text| text.contains(part)),
        };
        has(&Some(facts.model.clone()), &self.model)
            && has(&facts.last_user, &self.last_user)
            && has(&facts.tool_result, &self.tool_result_for)
            && has(&Some(facts.system.clone()), &self.system)
            && self
                .body
                .as_ref()
                .is_none_or(|part| facts.body.contains(part.as_str()))
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reply {
    /// Thinking chunks, sent before the text.
    #[serde(default)]
    pub thinking: Vec<String>,
    /// Text chunks, one stream event each.
    #[serde(default)]
    pub text: Vec<String>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default)]
    pub usage: Usage,
    /// `stop`, `length` or `tool`; absent: `tool` with tool calls, else `stop`.
    pub stop: Option<String>,

    /// A status other than 200 sends `body` instead of a stream.
    pub status: Option<u16>,
    #[serde(default)]
    pub headers: std::collections::BTreeMap<String, String>,
    pub body: Option<Value>,
    /// Sends exactly these strings, for a wire format without an encoder.
    pub raw: Option<Vec<String>>,

    /// Waits at this gate until the scenario releases it.
    pub gate: Option<String>,
    /// Stream events sent before the gate; absent: up to the first delta.
    pub gate_after: Option<usize>,
    /// Pause between stream events.
    #[serde(default)]
    pub delay_ms: u64,
    /// Splits the stream into pieces of this many bytes.
    pub chunk_bytes: Option<usize>,
    /// Drops the connection after this many stream events.
    pub cut_after: Option<usize>,
    /// Ends with an error inside the stream instead of a normal end.
    pub stream_error: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
}

impl Default for Usage {
    fn default() -> Self {
        Self {
            input: 100,
            output: 10,
            cached: 0,
        }
    }
}

impl Reply {
    pub fn stop_reason(&self) -> &str {
        match &self.stop {
            Some(stop) => stop,
            None if self.tool_calls.is_empty() => "stop",
            None => "tool",
        }
    }
}
