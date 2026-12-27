use std::collections::HashSet;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::{filled, text};
use crate::shape::{Contract, Refine};
use crate::{ToolRisk, UserInputRequest};

pub(crate) fn https_url(value: &mut Value, refine: &mut Refine) {
    if value
        .as_str()
        .is_some_and(|url| !url.starts_with("https://"))
    {
        refine.refine("Invalid input");
    }
}

pub(crate) fn asset_path(value: &mut Value, refine: &mut Refine) {
    let Some(path) = value.as_str() else { return };
    let bytes = path.as_bytes();
    let drive = bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if path.starts_with('/')
        || drive
        || path.contains('\\')
        || path.split('/').any(|part| part == "..")
    {
        refine.refine("Asset paths must be relative to the data directory");
    }
}

/// `conversationEventSchema`.
pub(crate) fn conversation_event(event: &mut Value, refine: &mut Refine) {
    let kind = text(event, "type");
    let representation = text(event, "llmRepresentation");
    let payload = &event["payload"];
    let response = kind == "tool_call_response";
    let from_model = text(payload, "origin") == "model";
    if response
        && (if from_model {
            representation != "tool_result"
        } else {
            !matches!(representation, "user" | "none")
        })
    {
        refine.add("Tool response representation contradicts its origin");
    }
    if response && !references_match(payload, from_model) {
        refine.add("Tool-response references contradict its origin");
    }
    if kind == "system_event"
        && matches!(text(payload, "subtype"), "execution_state" | "cache_warm")
        && representation != "none"
    {
        refine.add("Execution facts cannot contribute to context");
    }
}

/// A call of the model names its provider call; a user call names none.
fn references_match(call: &Value, from_model: bool) -> bool {
    ["providerCallId", "assistantEventId", "contentIndex"]
        .iter()
        .all(|key| {
            call.get(*key)
                .is_some_and(|value| value.is_null() != from_model)
        })
}

pub(crate) fn queued_input(input: &mut Value, refine: &mut Refine) {
    let source = text(input, "source");
    if (source == "system") == input["content"].is_string() {
        refine.add("System inputs require a notice; other sources require text");
    }
    if source != "parent_conversation" && !input["senderConversationId"].is_null() {
        refine.add("Only parent inputs may have a sender conversation");
    }
    if source == "parent_conversation" && input["senderConversationId"].is_null() {
        refine.add("Parent inputs require a sender");
    }
    if text(input, "deliveryTarget") == "specific_execution" && input["targetExecutionId"].is_null()
    {
        refine.add("Specific execution requires a target");
    }
}

pub(crate) fn submit_input(input: &mut Value, refine: &mut Refine) {
    let source = text(input, "source");
    if source == "parent_conversation" && !filled(input, "senderConversationId") {
        refine.add("Parent inputs require a sender");
    }
    if source == "user" && input.get("senderConversationId").is_some() {
        refine.add("User inputs cannot have a sender conversation");
    }
    if text(input, "deliveryTarget") == "specific_execution" && !filled(input, "targetExecutionId")
    {
        refine.add("Specific execution requires a target");
    }
}

pub(crate) fn tool_call(call: &mut Value, refine: &mut Refine) {
    let approval = &call["supervision"]["approval"];
    if approval.is_object()
        && (approval["toolCallId"] != call["id"] || approval["toolName"] != call["toolName"])
    {
        refine.at_path(
            &[json!("supervision"), json!("approval")],
            "Approval binding belongs to a different tool call",
        );
    }
    let interaction = &call["interaction"];
    if text(interaction, "kind") == "configuration_blocked"
        && interaction["resolution"].is_null()
        && text(call, "state") != "awaiting_input"
    {
        refine.at_path(
            &[json!("state")],
            "Unresolved configuration-blocked calls must await input",
        );
    }
    if !references_match(call, text(call, "origin") == "model") {
        refine.add("Tool-call references contradict its origin");
    }
}

/// `normalizeUserInputShape`: stored requests of one question, and questions
/// without ids.
pub(crate) fn user_input_shape(value: &mut Value) {
    let Some(request) = value.as_object_mut() else {
        return;
    };
    if let Some(Value::Array(questions)) = request.get_mut("questions") {
        for (index, question) in questions.iter_mut().enumerate() {
            if let Some(question) = question.as_object_mut()
                && !question.contains_key("id")
            {
                question.insert("id".to_owned(), json!(format!("q{}", index + 1)));
            }
        }
    } else if !request.contains_key("questions")
        && request.get("question").is_some_and(Value::is_string)
    {
        let mut question = request.clone();
        question.insert("id".to_owned(), json!("answer"));
        *value = json!({ "questions": [question] });
    }
}

pub(crate) fn user_input_options(options: &mut Value, refine: &mut Refine) {
    let Some(options) = options.as_array() else {
        return;
    };
    let labels: HashSet<&str> = options.iter().map(|option| text(option, "label")).collect();
    if labels.len() != options.len() {
        refine.add("Option labels must be unique");
    }
    let recommended = options
        .iter()
        .filter(|option| option["recommended"] == Value::Bool(true));
    if recommended.count() > 1 {
        refine.add("Only one option may be recommended");
    }
}

pub(crate) fn user_input_questions(questions: &mut Value, refine: &mut Refine) {
    let Some(questions) = questions.as_array() else {
        return;
    };
    let ids: HashSet<&str> = questions
        .iter()
        .map(|question| text(question, "id"))
        .collect();
    if ids.len() != questions.len() {
        refine.add("Question ids must be unique");
    }
}

/// Stored `effectiveRisk: "network"` reads as `external_read`.
pub(crate) fn legacy_risk(value: &mut Value) {
    if value == "network" {
        *value = json!("external_read");
    }
}

// Stored rows are read with serde alone, so the two conversions above also apply there.

pub(crate) fn stored_risk<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ToolRisk>, D::Error> {
    let mut value = Value::deserialize(deserializer)?;
    legacy_risk(&mut value);
    serde_json::from_value(value).map_err(D::Error::custom)
}

pub(crate) fn stored_user_input<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<UserInputRequest, D::Error> {
    let mut value = Value::deserialize(deserializer)?;
    user_input_shape(&mut value);
    serde_json::from_value(value).map_err(D::Error::custom)
}

/// `trustedResourceGrantsSchema`: the grants belong to the kind.
pub(crate) fn trusted_resource(resource: &mut Value, refine: &mut Refine) {
    fn holds<T: Contract>(grants: &Value) -> bool {
        grants.is_null() || crate::shape::normalize::<T>(grants).is_ok()
    }
    let kind = text(resource, "kind").to_owned();
    let Some(grants) = resource.get("grants") else {
        refine.at_path(
            &[json!("grants")],
            &format!("Kind {kind} does not take these grants"),
        );
        return;
    };
    let holds = match kind.as_str() {
        "extension" => holds::<crate::ExtensionGrantSnapshot>(grants),
        "mcp_server" => holds::<crate::McpGrantSnapshot>(grants),
        _ => holds::<crate::ConfigurationReviewSnapshot>(grants),
    };
    if !holds {
        refine.at_path(
            &[json!("grants")],
            &format!("Kind {kind} does not take these grants"),
        );
    }
}
