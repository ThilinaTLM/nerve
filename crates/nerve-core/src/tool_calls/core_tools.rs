//! `ask_user` and `plan_present`: tools that pause for the user.

use crate::assets::NewAsset;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::live::Cancel;
use crate::ports::{PortError, ProfileApply};
use crate::store;
use nerve_compat::{json as js, text, utf16};
use nerve_contracts::{AssetCategory, InputSource, ToolCall, UserInputRequest};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::Path;

pub(super) enum CoreOutcome {
    Completed(Value),
    /// The interaction the call waits with.
    Awaiting(Value),
}

/// What a resolution of a paused core tool leads to.
pub(super) enum CoreResolution {
    Result(Value),
    Transition { transition: Value, result: Value },
}

/// The issues of a schema refinement, as JavaScript prints them.
fn refinement(path: &[Value], message: &str) -> Error {
    let issues = json!([{ "code": "custom", "path": path, "message": message }]);
    Error::invalid(js::stringify_pretty(&issues).unwrap_or_else(|_| message.to_owned()))
}

/// Accepts the short forms: questions without ids, or one bare question.
pub(crate) fn normalize_user_input(arguments: &Map<String, Value>) -> Result<UserInputRequest> {
    let mut value = Value::Object(arguments.clone());
    if let Some(questions) = value.get_mut("questions").and_then(Value::as_array_mut) {
        for (index, question) in questions.iter_mut().enumerate() {
            if let Value::Object(question) = question
                && !question.contains_key("id")
            {
                question.insert("id".into(), format!("q{}", index + 1).into());
            }
        }
    } else if !arguments.contains_key("questions") && value["question"].is_string() {
        value["id"] = "answer".into();
        value = json!({ "questions": [value] });
    }
    let request: UserInputRequest = serde_json::from_value(value)?;
    let count = request.questions.len();
    if !(1..=20).contains(&count) {
        return Err(Error::invalid("questions must contain 1 to 20 items"));
    }
    let mut ids = HashSet::new();
    for (index, question) in request.questions.iter().enumerate() {
        let question = serde_json::to_value(question)?;
        let id = question["id"].as_str().unwrap_or_default();
        let valid = !id.is_empty()
            && id.len() <= 40
            && id.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
            });
        if !valid {
            return Err(Error::invalid(format!(
                "questions[{index}].id must match ^[a-z0-9_-]{{1,40}}$"
            )));
        }
        let options = question["options"].as_array().cloned().unwrap_or_default();
        if options.len() > 10 {
            return Err(Error::invalid("a question takes at most 10 options"));
        }
        let path = [json!("questions"), json!(index), json!("options")];
        let labels: HashSet<&str> = options
            .iter()
            .filter_map(|option| option["label"].as_str())
            .collect();
        if labels.len() != options.len() {
            return Err(refinement(&path, "Option labels must be unique"));
        }
        let recommended = options
            .iter()
            .filter(|option| option["recommended"] == true)
            .count();
        if recommended > 1 {
            return Err(refinement(&path, "Only one option may be recommended"));
        }
        ids.insert(id.to_owned());
    }
    if ids.len() != count {
        return Err(refinement(
            &[json!("questions")],
            "Question ids must be unique",
        ));
    }
    Ok(request)
}

fn normalize_answer(value: &Value) -> Option<Value> {
    let (option, text_value) = match value {
        Value::String(text) => (None, Some(text.clone())),
        Value::Array(parts) => {
            let joined: Vec<&str> = parts
                .iter()
                .filter_map(Value::as_str)
                .map(text::trim)
                .filter(|part| !part.is_empty())
                .collect();
            (None, Some(joined.join(", ")))
        }
        other => (
            other["option"].as_str().map(str::to_owned),
            other["text"].as_str().map(str::to_owned),
        ),
    };
    let mut answer = Map::new();
    for (key, value) in [("option", option), ("text", text_value)] {
        if let Some(value) = value.as_deref().map(text::trim)
            && !value.is_empty()
        {
            answer.insert(key.into(), value.into());
        }
    }
    (!answer.is_empty()).then_some(answer.into())
}

fn answers(call: &ToolCall, resolution: &Value) -> Result<Value> {
    let interaction = serde_json::to_value(&call.interaction)?;
    let request = if interaction["kind"] == "user_input" {
        interaction["request"]
            .as_object()
            .cloned()
            .unwrap_or_default()
    } else {
        call.arguments.clone()
    };
    let dismissed = resolution["dismissed"] == true;
    let mut questions = Vec::new();
    for question in normalize_user_input(&request)?.questions {
        let question = serde_json::to_value(question)?;
        let answer = (!dismissed)
            .then(|| resolution["answers"].get(question["id"].as_str().unwrap_or_default()))
            .flatten()
            .and_then(normalize_answer);
        let mut item = Map::new();
        item.insert("id".into(), question["id"].clone());
        item.insert("question".into(), question["question"].clone());
        match answer {
            Some(answer) => item.insert("answer".into(), answer),
            None => item.insert("skipped".into(), true.into()),
        };
        questions.push(Value::Object(item));
    }
    let mut result = Map::new();
    result.insert("questions".into(), questions.into());
    if dismissed {
        result.insert("dismissed".into(), true.into());
    }
    Ok(json!({ "content": js::stringify(&result)? }))
}

fn approved(feedback: &Value) -> Value {
    let mut details = json!({ "decision": "approve" });
    if !feedback.is_null() {
        details["feedback"] = feedback.clone();
    }
    json!({ "content": "Plan approved.", "details": details })
}

/// The first six lines, for lists.
fn summary(content: &str) -> String {
    let lines: Vec<&str> = content
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .take(6)
        .collect();
    utf16::slice(text::trim(&lines.join("\n")), 0, Some(2_000))
}

impl Engine {
    pub(super) async fn run_core_tool(
        &self,
        call: &ToolCall,
        cancel: &Cancel,
    ) -> std::result::Result<CoreOutcome, PortError> {
        match call.tool_name.as_str() {
            "ask_user" => {
                let request = normalize_user_input(&call.arguments).map_err(to_port)?;
                Ok(CoreOutcome::Awaiting(
                    json!({ "kind": "user_input", "request": request }),
                ))
            }
            "plan_present" => self.present_plan(call, cancel).await,
            "async_bash" => {
                let content = self
                    .async_bash_tool(&call.conversation_id, &call.arguments)
                    .await
                    .map_err(to_port)?;
                Ok(CoreOutcome::Completed(json!({ "content": content })))
            }
            "subagent_prompt" => self.subagent_prompt(call).await.map(CoreOutcome::Completed),
            "subagent_status" => self.subagent_status(call).await.map(CoreOutcome::Completed),
            "subagent_stop" => self.subagent_stop(call).await.map(CoreOutcome::Completed),
            other => Err(PortError::new(format!("Unknown core tool: {other}"))),
        }
    }

    async fn present_plan(
        &self,
        call: &ToolCall,
        cancel: &Cancel,
    ) -> std::result::Result<CoreOutcome, PortError> {
        let configuration = &self.ports().configuration;
        let path = match call.arguments.get("file_path") {
            Some(Value::String(path)) if !path.is_empty() => path.clone(),
            _ => return Err(PortError::new("A plan file_path is required")),
        };
        let capture_id = self.live().captures.get(&call.id).cloned();
        let profile = configuration
            .plan_approval_profile(&call.conversation_id, capture_id.as_deref())
            .await?;
        let preview = configuration
            .profile_preview(&call.conversation_id, &profile)
            .await?;
        if preview["status"] != "ready" {
            let diagnostics = match preview["diagnostics"].as_array() {
                Some(diagnostics) if !diagnostics.is_empty() => preview["diagnostics"].clone(),
                _ => json!([{
                    "scope": "conversation",
                    "scopeId": call.conversation_id,
                    "document": "agent",
                    "path": "config/agent.json",
                    "code": "profile-unavailable",
                    "pointer": "/appliedProfile",
                    "affectedCapability": "plan-review",
                    "recoveryChoices": ["retry", "reload"],
                }]),
            };
            return Ok(CoreOutcome::Awaiting(json!({
                "kind": "configuration_blocked",
                "request": { "diagnostics": diagnostics },
            })));
        }
        let content = configuration
            .read_plan(&call.conversation_id, &path, cancel.token.clone())
            .await?;
        if cancel.is_cancelled() {
            return Err(PortError {
                cancelled: true,
                ..PortError::new("Cancelled")
            });
        }
        let logical_path = format!(
            "conversations/{}/tool-calls/{}/plan.md",
            call.conversation_id, call.id
        );
        let asset = self
            .write_asset(
                NewAsset {
                    conversation_id: call.conversation_id.clone(),
                    tool_call_id: Some(call.id.clone()),
                    async_bash_id: None,
                    category: AssetCategory::Plan,
                    logical_path,
                    media_type: Some("text/markdown".into()),
                },
                content.clone().into_bytes(),
            )
            .await
            .map_err(to_port)?;
        let title = Path::new(&path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let preview = &preview["preview"];
        Ok(CoreOutcome::Awaiting(json!({
            "kind": "plan_review",
            "request": {
                "targetProfile": preview["targetProfile"],
                "expectedRevision": preview["expectedRevision"],
                "expectedDigest": preview["expectedDigest"],
                "assetId": asset.id,
                "path": self.asset_path(&asset.logical_path).map_err(to_port)?,
                "title": title,
                "summary": summary(&content),
                "content": content,
            },
        })))
    }

    async fn refresh_confirmation(
        &self,
        conversation_id: &str,
        profile: &str,
        reason: &str,
    ) -> std::result::Result<Value, PortError> {
        let preview = self
            .ports()
            .configuration
            .profile_preview(conversation_id, profile)
            .await?;
        Ok(if preview["status"] == "ready" {
            json!({
                "status": "refresh_required",
                "reason": reason,
                "diagnostics": [],
                "preview": preview["preview"],
            })
        } else {
            preview
        })
    }

    /// Applies a user's answer to a core tool that paused.
    pub(super) async fn resolve_core_tool(
        &self,
        call: &ToolCall,
        resolution: &Value,
    ) -> std::result::Result<CoreResolution, PortError> {
        match call.tool_name.as_str() {
            "ask_user" => {
                let result = answers(call, resolution).map_err(to_port)?;
                if resolution["dismissed"] == true && resolution["stop"] == true {
                    let id = call.conversation_id.clone();
                    self.unit(move |unit| {
                        // A prompt the user already queued starts the next run. Without one,
                        // finished background work must not start it.
                        let prompted = store::inputs::list(unit.db, &id)?
                            .iter()
                            .any(|input| input.source == InputSource::User);
                        if prompted {
                            return Ok(());
                        }
                        unit.set_paused(&id, true)
                    })
                    .await
                    .map_err(to_port)?;
                }
                Ok(CoreResolution::Result(result))
            }
            "plan_present" if resolution["decision"] == "approve" => {
                let interaction = serde_json::to_value(&call.interaction)
                    .map_err(|error| PortError::new(error.to_string()))?;
                if interaction["kind"] != "plan_review" {
                    return Err(PortError::new("Missing captured plan review"));
                }
                let request = &interaction["request"];
                if !request["content"].is_string() {
                    return Err(PortError::new(
                        "Captured plan content is unavailable; present the plan again.",
                    ));
                }
                let confirmation = &resolution["confirmation"];
                let target = &confirmation["targetProfile"];
                let expected = &request["targetProfile"];
                let mismatch = if target["name"] != expected["name"]
                    || target["digest"] != expected["digest"]
                {
                    Some("target_changed")
                } else if confirmation["expectedRevision"] != request["expectedRevision"]
                    || confirmation["expectedDigest"] != request["expectedDigest"]
                {
                    Some("configuration_changed")
                } else {
                    None
                };
                let transition = match mismatch {
                    Some(reason) => {
                        let name = expected["name"].as_str().unwrap_or_default();
                        self.refresh_confirmation(&call.conversation_id, name, reason)
                            .await?
                    }
                    None => {
                        let applied = self
                            .ports()
                            .configuration
                            .profile_apply(ProfileApply {
                                conversation_id: call.conversation_id.clone(),
                                confirmation: confirmation.clone(),
                                plan_tool_call_id: Some(call.id.clone()),
                            })
                            .await?;
                        // The new settings are a row change of their own, before the call
                        // settles and the implementation is queued.
                        self.publish_agent_summary(&call.conversation_id)
                            .await
                            .map_err(to_port)?;
                        serde_json::to_value(applied)
                            .map_err(|error| PortError::new(error.to_string()))?
                    }
                };
                Ok(CoreResolution::Transition {
                    transition,
                    result: approved(&resolution["feedback"]),
                })
            }
            "plan_present" => {
                let id = call.conversation_id.clone();
                self.unit(move |unit| unit.set_paused(&id, true))
                    .await
                    .map_err(to_port)?;
                let feedback = &resolution["feedback"];
                let suffix = match feedback.as_str() {
                    Some(feedback) if !feedback.is_empty() => format!(" {feedback}"),
                    _ => String::new(),
                };
                let mut details = json!({ "decision": resolution["decision"] });
                if !feedback.is_null() {
                    details["feedback"] = feedback.clone();
                }
                Ok(CoreResolution::Result(json!({
                    "content": format!("Plan rejected.{suffix}"),
                    "details": details,
                })))
            }
            _ => Ok(CoreResolution::Result(json!({
                "content": js::stringify(resolution)
                    .map_err(|error| PortError::new(error.to_string()))?,
            }))),
        }
    }

    /// Re-enters an accepted plan approval, after a restart or a failed commit. It only
    /// previews; it cannot apply or enqueue.
    pub(super) async fn recover_core_tool(
        &self,
        call: &ToolCall,
    ) -> std::result::Result<CoreResolution, PortError> {
        if call.tool_name != "plan_present" {
            return Err(PortError::new("Plan transition recovery is not configured"));
        }
        let interaction = serde_json::to_value(&call.interaction)
            .map_err(|error| PortError::new(error.to_string()))?;
        let resolution = &interaction["resolution"];
        if resolution["decision"] != "approve" {
            return Err(PortError::new("No accepted plan approval to refresh"));
        }
        let name = resolution["confirmation"]["targetProfile"]["name"]
            .as_str()
            .unwrap_or_default();
        let transition = self
            .refresh_confirmation(&call.conversation_id, name, "configuration_changed")
            .await?;
        Ok(CoreResolution::Transition {
            transition,
            result: approved(&resolution["feedback"]),
        })
    }
}

fn to_port(error: Error) -> PortError {
    PortError::new(error.message)
}
