//! What a rule can match on, read from a request of any supported wire format.

use serde_json::Value;

use super::wire::Api;

#[derive(Debug, Default)]
pub struct Facts {
    pub model: String,
    pub system: String,
    /// The newest message's text, when the newest message is the user's.
    pub last_user: Option<String>,
    /// The tool call id (Google: the id, if the client sends one, and the
    /// tool name), when the newest message is a tool result.
    pub tool_result: Option<String>,
    pub body: String,
}

/// The text in a string, a part or a list of parts.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().map(text).collect::<Vec<_>>().join("\n"),
        Value::Object(part) => ["text", "content", "parts"]
            .iter()
            .find_map(|key| part.get(*key))
            .map(text)
            .unwrap_or_default(),
        _ => String::new(),
    }
}

pub fn facts(api: Api, path: &str, body: &str) -> Facts {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let mut facts = Facts {
        model: json["model"].as_str().unwrap_or_default().to_owned(),
        body: body.to_owned(),
        ..Facts::default()
    };
    let list = |key: &str| json[key].as_array().cloned().unwrap_or_default();
    match api {
        Api::Completions => {
            for message in list("messages") {
                match message["role"].as_str() {
                    Some("system" | "developer") => facts.system += &text(&message["content"]),
                    Some("user") => newest(&mut facts, Some(text(&message["content"])), None),
                    Some("tool") => {
                        let id = message["tool_call_id"].as_str().map(str::to_owned);
                        newest(&mut facts, None, id);
                    }
                    _ => newest(&mut facts, None, None),
                }
            }
        }
        Api::Responses => {
            facts.system = text(&json["instructions"]);
            for item in list("input") {
                match (item["role"].as_str(), item["type"].as_str()) {
                    (Some("system" | "developer"), _) => facts.system += &text(&item["content"]),
                    (Some("user"), _) => newest(&mut facts, Some(text(&item["content"])), None),
                    (_, Some("function_call_output")) => {
                        let id = item["call_id"].as_str().map(str::to_owned);
                        newest(&mut facts, None, id);
                    }
                    _ => newest(&mut facts, None, None),
                }
            }
        }
        Api::Anthropic => {
            facts.system = text(&json["system"]);
            for message in list("messages") {
                if message["role"] != "user" {
                    newest(&mut facts, None, None);
                    continue;
                }
                let result = message["content"].as_array().and_then(|parts| {
                    parts
                        .iter()
                        .rev()
                        .find(|part| part["type"] == "tool_result")
                        .and_then(|part| part["tool_use_id"].as_str())
                });
                match result {
                    Some(id) => {
                        let id = id.to_owned();
                        newest(&mut facts, None, Some(id));
                    }
                    None => newest(&mut facts, Some(text(&message["content"])), None),
                }
            }
        }
        Api::Google => {
            // The model is in the path: `/v1beta/models/<model>:streamGenerateContent`.
            facts.model = path
                .rsplit('/')
                .next()
                .and_then(|last| last.split(':').next())
                .unwrap_or_default()
                .to_owned();
            facts.system = text(&json["systemInstruction"]);
            for content in list("contents") {
                if content["role"] != "user" {
                    newest(&mut facts, None, None);
                    continue;
                }
                let result = content["parts"].as_array().and_then(|parts| {
                    parts
                        .iter()
                        .rev()
                        .find_map(|part| part.get("functionResponse"))
                });
                match result {
                    Some(result) => {
                        let id = format!(
                            "{} {}",
                            result["id"].as_str().unwrap_or_default(),
                            result["name"].as_str().unwrap_or_default()
                        );
                        newest(&mut facts, None, Some(id));
                    }
                    None => newest(&mut facts, Some(text(&content["parts"])), None),
                }
            }
        }
    }
    facts
}

fn newest(facts: &mut Facts, user: Option<String>, tool: Option<String>) {
    facts.last_user = user;
    facts.tool_result = tool;
}

#[cfg(test)]
#[path = "tests/request.rs"]
mod tests;
