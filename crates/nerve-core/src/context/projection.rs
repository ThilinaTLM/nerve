//! Model messages of a root-to-head path. Messages are pi's JSON.

use super::clearing::{ClearingPolicy, cleared_tool_output_text, plan_clearing};
use crate::error::{Error, Result};
use crate::event::Event;
use nerve_compat::json::WholeNumber as _;
use nerve_contracts::{ConversationEventType as Kind, LlmRepresentation};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// What the projection needs from files, loaded before.
#[derive(Debug, Clone, Default)]
pub struct ProjectionOptions {
    /// Base64 of the images named by agent projections. Without it images are named only.
    pub images: Option<HashMap<String, String>>,
    /// By response event id: the readable file holding the call's full output.
    pub output_paths: HashMap<String, String>,
    /// Replaces older large tool results with a stub; absent keeps every result intact.
    pub clearing: Option<ClearingPolicy>,
}

#[derive(Debug, Clone)]
pub struct Projected<'a> {
    pub event: &'a Event,
    pub message: Value,
}

pub const SUMMARY_PREFIX: &str =
    "The conversation history before this point was compacted into the following summary:

<summary>
";
pub const SUMMARY_SUFFIX: &str = "
</summary>";

/// The last compaction and the events that are still in the context after it.
pub fn select_context_events(path: &[Event]) -> Result<(Option<&Event>, Vec<&Event>)> {
    let Some(index) = path
        .iter()
        .rposition(|event| event.kind == Kind::Compaction)
    else {
        return Ok((None, path.iter().collect()));
    };
    let compaction = &path[index];
    let start = match compaction.payload.get("firstKeptEventId") {
        None | Some(Value::Null) => Some(index),
        Some(first) => path
            .iter()
            .position(|event| first.as_str() == Some(event.id.as_str())),
    };
    let Some(start) = start.filter(|start| *start <= index) else {
        return Err(Error::internal(
            "Compaction boundary is not on the selected path",
        ));
    };
    let events = path[start..index]
        .iter()
        .chain(&path[index + 1..])
        .filter(|event| event.kind != Kind::Compaction)
        .collect();
    Ok((Some(compaction), events))
}

/// `Date.parse` of an event time.
pub(crate) fn timestamp(event: &Event) -> Value {
    // Stored times are UTC.
    nerve_compat::date::parse(&event.created_at)
        .map_or(Value::Null, |parsed| parsed.epoch_ms(0).into())
}

fn user(content: Value, event: &Event) -> Value {
    json!({ "role": "user", "content": content, "timestamp": timestamp(event) })
}

fn text_user(text: String, event: &Event) -> Value {
    user(json!([{ "type": "text", "text": text }]), event)
}

/// The text a task notice or harness event reaches the model with.
pub fn harness_text(subtype: &str, content: &str) -> String {
    let tag = if subtype == "task_result" {
        "background_task_update"
    } else {
        "harness_event"
    };
    format!("<{tag}>\nThis is a harness event, not a user request.\n{content}\n</{tag}>")
}

fn resolve_projection(projection: Option<&Value>, options: &ProjectionOptions) -> Value {
    let blocks = projection.and_then(Value::as_array);
    let resolved = blocks.into_iter().flatten().map(|block| {
        if block["type"] != "image" {
            return block.clone();
        }
        let asset = block["assetId"].as_str().unwrap_or_default();
        match &options.images {
            Some(images) => {
                let mut image = Map::new();
                image.insert("type".into(), "image".into());
                image.insert("mimeType".into(), block["mimeType"].clone());
                if let Some(data) = images.get(asset) {
                    image.insert("data".into(), data.clone().into());
                }
                Value::Object(image)
            }
            None => json!({ "type": "text", "text": format!("[Image asset: {asset}]") }),
        }
    });
    Value::Array(resolved.collect())
}

/// Messages with their source events. Results follow their assistant message.
pub fn project_model_messages<'a>(
    path: &'a [Event],
    options: &ProjectionOptions,
) -> Result<Vec<Projected<'a>>> {
    let (compaction, events) = select_context_events(path)?;
    let mut projected = Vec::new();
    let mut add = |event: &'a Event, message: Value| projected.push(Projected { event, message });
    if let Some(compaction) = compaction {
        let summary = compaction.text("summary").unwrap_or_default();
        add(
            compaction,
            text_user(
                format!("{SUMMARY_PREFIX}{summary}{SUMMARY_SUFFIX}"),
                compaction,
            ),
        );
    }
    let mut responses = HashMap::<(&str, u64), &'a Event>::new();
    for event in &events {
        if event.kind != Kind::ToolCallResponse || event.text("origin") != Some("model") {
            continue;
        }
        if let (Some(assistant), Some(index)) = (
            event.text("assistantEventId"),
            event.payload["contentIndex"].whole_u64(),
        ) {
            responses.entry((assistant, index)).or_insert(event);
        }
    }
    for event in events {
        if event.llm_representation == LlmRepresentation::None {
            continue;
        }
        match event.kind {
            Kind::UserMessage => add(
                event,
                user(event.text("text").unwrap_or_default().into(), event),
            ),
            Kind::AssistantMessage => {
                let mut message = Map::new();
                message.insert("role".into(), "assistant".into());
                if let Value::Object(payload) = &event.payload {
                    message.extend(payload.clone());
                }
                message.insert("timestamp".into(), timestamp(event));
                add(event, Value::Object(message));
                let content = event.payload["content"].as_array();
                for (index, block) in content.into_iter().flatten().enumerate() {
                    if block["type"] != "toolCall" {
                        continue;
                    }
                    let response = responses
                        .get(&(event.id.as_str(), index as u64))
                        .copied()
                        .filter(|response| {
                            response.payload.get("providerCallId") == block.get("id")
                                && response.payload.get("toolName") == block.get("name")
                        });
                    let content = match response {
                        Some(response) => {
                            resolve_projection(response.payload.get("agentProjection"), options)
                        }
                        None => json!([{ "type": "text", "text": "Tool call was interrupted" }]),
                    };
                    let failed = response
                        .is_none_or(|response| response.text("outcome") != Some("completed"));
                    let source = response.unwrap_or(event);
                    add(
                        source,
                        json!({
                            "role": "toolResult",
                            "toolCallId": block["id"],
                            "toolName": block["name"],
                            "content": content,
                            "isError": failed,
                            "timestamp": timestamp(source),
                        }),
                    );
                }
            }
            Kind::ToolCallResponse => {
                if event.text("origin") == Some("user")
                    && event.llm_representation == LlmRepresentation::User
                {
                    let content = resolve_projection(event.payload.get("agentProjection"), options);
                    add(event, user(content, event));
                }
            }
            Kind::SystemEvent => {
                let subtype = event.text("subtype").unwrap_or_default();
                if subtype != "execution_state" && subtype != "cache_warm" {
                    let text = harness_text(subtype, event.text("text").unwrap_or_default());
                    add(event, text_user(text, event));
                }
            }
            Kind::Compaction => {}
        }
    }
    // Only the provider-visible history changes; events and output files keep full results.
    if let Some(policy) = options.clearing {
        for index in plan_clearing(&projected, policy) {
            let item = &mut projected[index];
            if item.event.kind != Kind::ToolCallResponse || item.message["role"] != "toolResult" {
                continue;
            }
            let path = options.output_paths.get(&item.event.id);
            let text = cleared_tool_output_text(item.event, path.map(String::as_str));
            item.message["content"] = json!([{ "type": "text", "text": text }]);
        }
    }
    Ok(projected)
}

/// The path is root-to-head (oldest first).
pub fn build_model_messages(path: &[Event], options: &ProjectionOptions) -> Result<Vec<Value>> {
    Ok(project_model_messages(path, options)?
        .into_iter()
        .map(|item| item.message)
        .collect())
}
