//! Settlement: exactly one response per call, with its result files.

use super::is_unadvertised;
use crate::assets::NewAsset;
use crate::change::{Change, ToolCallChange};
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::ports::{BackgroundProcess, ProjectionInput};
use crate::store;
use nerve_compat::{json as js, utf16};
use nerve_contracts::{
    AgentProjectionSnapshot, Asset, AssetCategory, ConversationEventType, InputSubmitParams,
    LlmRepresentation, ToolArtifactClaim, ToolCall, ToolCallOrigin, ToolCallState,
};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::watch;

/// The parts of a response that come from the result.
struct PreparedResult {
    agent_projection: Vec<Value>,
    snapshot: Value,
    user: Value,
    asset_ids: Vec<String>,
}

/// Keeps the reviewed plan for the transcript, not for the agent.
fn review_display_result(call: &ToolCall, outcome: &str, result: &Value) -> Result<Value> {
    let mut result = result.clone();
    let interaction = serde_json::to_value(&call.interaction)?;
    let resolution = &interaction["resolution"];
    if call.tool_name != "plan_present"
        || outcome != "completed"
        || interaction["kind"] != "plan_review"
        || !resolution.is_object()
    {
        return Ok(result);
    }
    let request = &interaction["request"];
    let mut review = Map::new();
    review.insert("id".into(), call.id.clone().into());
    for (key, source) in [
        ("title", "title"),
        ("summary", "summary"),
        ("content", "content"),
        ("planPath", "path"),
    ] {
        if let Some(value) = request.get(source) {
            review.insert(key.into(), value.clone());
        }
    }
    let status = if resolution["decision"] == "approve" {
        "accepted"
    } else {
        "changes_requested"
    };
    review.insert("status".into(), status.into());
    if let Some(feedback) = resolution.get("feedback") {
        review.insert("feedback".into(), feedback.clone());
    }
    let mut details = result["details"].as_object().cloned().unwrap_or_default();
    details.insert("review".into(), review.into());
    result["details"] = details.into();
    Ok(result)
}

/// The prompt that starts the implementation of an approved plan.
fn plan_implementation(call: &ToolCall) -> Result<Option<InputSubmitParams>> {
    let interaction = serde_json::to_value(&call.interaction)?;
    let resolution = &interaction["resolution"];
    if call.tool_name != "plan_present"
        || interaction["kind"] != "plan_review"
        || resolution["decision"] != "approve"
    {
        return Ok(None);
    }
    let request = &interaction["request"];
    if !request["content"].is_string() {
        return Err(Error::conflict(
            "Captured plan content is unavailable; present the plan again.",
        ));
    }
    let feedback = match resolution["feedback"].as_str() {
        Some(feedback) if !feedback.is_empty() => format!("\n\nApproval feedback:\n{feedback}"),
        _ => String::new(),
    };
    let id = js::stringify(&[&call.conversation_id, &call.id])?;
    Ok(Some(serde_json::from_value(json!({
        "conversationId": call.conversation_id,
        "inputId": format!("plan-implementation:{id}"),
        "source": "user",
        "text": format!(
            "The user has accepted the plan. Please implement it.\n\nPlan file: {}{feedback}",
            request["path"].as_str().unwrap_or_default()
        ),
    }))?))
}

/// Stores each result's text once: `content` is what readers use first.
fn without_redundant_text(mut result: Value) -> Value {
    let Some(content) = result["content"].as_str().map(str::to_owned) else {
        return result;
    };
    let Some(members) = result.as_object_mut() else {
        return result;
    };
    members.shift_remove("stdout");
    members.shift_remove("stderr");
    let repeated = members
        .get("contentBlocks")
        .and_then(Value::as_array)
        .is_some_and(|blocks| {
            let texts: Option<Vec<&str>> = blocks
                .iter()
                .map(|block| {
                    (block["type"] == "text")
                        .then(|| block["text"].as_str())
                        .flatten()
                })
                .collect();
            texts.is_some_and(|texts| texts.join("\n") == content)
        });
    if repeated {
        members.shift_remove("contentBlocks");
    }
    result
}

fn normalized(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let mut out = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    let info = match std::fs::symlink_metadata(directory) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        info => info?,
    };
    if !info.is_dir() {
        return Err(Error::internal(
            "Tool artifact directory must be a regular directory",
        ));
    }
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(Error::internal("Tool artifacts must not be symlinks"));
        }
        if kind.is_dir() {
            collect_files(&entry.path(), files)?;
        } else if kind.is_file() {
            files.push(entry.path());
        }
    }
    Ok(())
}

/// Images of one result as assets, each stored once.
struct Images<'a> {
    engine: &'a Engine,
    call: &'a ToolCall,
    base: &'a str,
    ids: Vec<String>,
    stored: HashMap<String, Value>,
}

impl Images<'_> {
    async fn save(&mut self, block: &Value) -> Result<Value> {
        let data = block["data"].as_str().unwrap_or_default();
        let mime_type = block["mimeType"].as_str().unwrap_or_default();
        let key = format!("{mime_type}:{data}");
        if let Some(stored) = self.stored.get(&key) {
            return Ok(stored.clone());
        }
        let input = NewAsset {
            conversation_id: self.call.conversation_id.clone(),
            tool_call_id: Some(self.call.id.clone()),
            async_bash_id: None,
            category: AssetCategory::Image,
            logical_path: format!("{}/images/{}", self.base, self.ids.len()),
            media_type: Some(mime_type.to_owned()),
        };
        let bytes = nerve_compat::base64::decode(data);
        let asset = self.engine.write_asset(input, bytes).await?;
        let reference = json!({ "type": "image", "assetId": asset.id, "mimeType": mime_type });
        self.ids.push(asset.id);
        self.stored.insert(key, reference.clone());
        Ok(reference)
    }
}

impl Engine {
    async fn prepare_result(
        &self,
        call: &ToolCall,
        outcome: &str,
        result: &Value,
        project_dir: Option<String>,
    ) -> Result<PreparedResult> {
        let base = format!(
            "conversations/{}/tool-calls/{}",
            call.conversation_id, call.id
        );
        let mut images = Images {
            engine: self,
            call,
            base: &base,
            ids: Vec::new(),
            stored: HashMap::new(),
        };
        let mut complete = review_display_result(call, outcome, result)?;
        if let Some(blocks) = result["contentBlocks"].as_array() {
            let mut stored = Vec::with_capacity(blocks.len());
            for block in blocks {
                stored.push(if block["type"] == "image" {
                    images.save(block).await?
                } else {
                    block.clone()
                });
            }
            complete["contentBlocks"] = stored.into();
        }
        let owned = |category, logical_path: String, media_type: Option<&str>| NewAsset {
            conversation_id: call.conversation_id.clone(),
            tool_call_id: Some(call.id.clone()),
            async_bash_id: None,
            category,
            logical_path,
            media_type: media_type.map(str::to_owned),
        };
        let full = js::stringify(&without_redundant_text(complete.clone()))?;
        let payload = self
            .write_asset(
                owned(
                    AssetCategory::Payload,
                    format!("{base}/result.json"),
                    Some("application/json"),
                ),
                full.into_bytes(),
            )
            .await?;
        let directory = self.asset_path(&format!("{base}/files"))?;
        let scanned = directory.clone();
        let files = self
            .blocking(move || {
                let mut files = Vec::new();
                collect_files(&scanned, &mut files)?;
                Ok(files)
            })
            .await?;
        let mut artifacts: Vec<Asset> = Vec::new();
        for file in files {
            let relative: Vec<_> = file
                .strip_prefix(&directory)
                .map_err(|_| Error::internal("Tool artifact escapes its directory"))?
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            let logical_path = format!("{base}/files/{}", relative.join("/"));
            artifacts.push(
                self.register_asset(owned(AssetCategory::Report, logical_path, None))
                    .await?,
            );
        }
        let mut validated = Vec::new();
        let claims = result["details"]["outputLimits"]["artifacts"].as_array();
        for raw in claims.into_iter().flatten() {
            let Ok(claim) = serde_json::from_value::<ToolArtifactClaim>(raw.clone()) else {
                continue;
            };
            let claimed = match (&claim.path, &claim.logical_path) {
                (Some(path), _) => normalized(Path::new(path)),
                (None, Some(logical)) => match self.asset_path(logical) {
                    Ok(path) => path,
                    Err(_) => continue,
                },
                (None, None) => continue,
            };
            let Some((asset, path)) = artifacts.iter().find_map(|asset| {
                let path = self.asset_path(&asset.logical_path).ok()?;
                (path == claimed).then_some((asset, path))
            }) else {
                continue;
            };
            validated.push(json!({
                "version": 1,
                "id": asset.id,
                "role": claim.role,
                "access": { "kind": "agent_file", "path": path },
                "availability": "available",
                "format": claim.format,
                "size": { "bytes": asset.byte_length },
                "label": claim.label,
                "recommendedTools": claim.recommended_tools,
            }));
        }
        let payload_artifact = json!({
            "version": 1,
            "id": payload.id,
            "role": "overflow_recovery",
            "access": { "kind": "agent_file", "path": self.asset_path(&payload.logical_path)? },
            "availability": "available",
            "format": { "kind": "json", "mediaType": "application/json", "encoding": "utf-8" },
            "size": { "bytes": payload.byte_length },
            "label": "Complete tool result payload",
            "recommendedTools": ["read", "grep"],
        });
        let denied_by_user = outcome == "denied"
            && serde_json::to_value(&call.interaction)?["resolution"].is_object();
        let projected = self
            .ports()
            .catalog
            .project_result(ProjectionInput {
                tool_name: call.tool_name.clone(),
                project_dir,
                args: call.arguments.clone(),
                result: result.clone(),
                complete_result: complete,
                outcome: serde_json::from_value(outcome.into())?,
                artifacts: validated,
                payload_artifact,
                denied_by_user,
            })
            .await?;
        let mut blocks = Vec::with_capacity(projected.blocks.len());
        for block in projected.blocks {
            blocks.push(if block["type"] == "image" {
                images.save(&block).await?
            } else {
                block
            });
        }
        // A producer that already reduced its output recorded the real reduction.
        let producer = &result["details"]["agentProjectionSnapshot"];
        let snapshot = if projected.snapshot["fastPath"] == true
            && serde_json::from_value::<AgentProjectionSnapshot>(producer.clone()).is_ok()
        {
            producer.clone()
        } else {
            projected.snapshot
        };
        let mut asset_ids = vec![payload.id];
        asset_ids.extend(artifacts.into_iter().map(|asset| asset.id));
        asset_ids.extend(images.ids);
        Ok(PreparedResult {
            agent_projection: blocks,
            snapshot,
            user: projected.user,
            asset_ids,
        })
    }

    /// Writes the call's response and removes its row, once. A caller that finds the call
    /// being settled waits for that settlement.
    pub(crate) async fn settle(
        &self,
        call: &ToolCall,
        outcome: &'static str,
        result: Value,
        claim: Option<String>,
    ) -> Result<()> {
        if self.closed() {
            return Ok(());
        }
        let (done, running) = watch::channel(());
        let other = {
            let mut live = self.live();
            let other = live.settlements.get(&call.id).cloned();
            if other.is_none() {
                live.settlements.insert(call.id.clone(), running);
            }
            other
        };
        if let Some(mut other) = other {
            let _ = other.changed().await;
            return Ok(());
        }
        let settled = self.persist_settlement(call, outcome, result, claim).await;
        self.live().settlements.remove(&call.id);
        drop(done);
        settled
    }

    async fn persist_settlement(
        &self,
        call: &ToolCall,
        outcome: &'static str,
        result: Value,
        claim: Option<String>,
    ) -> Result<()> {
        // A claim that the row no longer holds lost the call to someone else.
        fn owned(row: &ToolCall, claim: &Option<String>) -> bool {
            (claim.is_none() || row.execution_claim == *claim)
                && (row.state != ToolCallState::Running || row.execution_claim == *claim)
        }
        let Some(current) = self.call(&call.id).await? else {
            return Ok(());
        };
        if !owned(&current, &claim) {
            return Ok(());
        }
        // An extension's tool is the one of the call's project. Without a project
        // context only the global catalog applies.
        let project_dir = if super::CORE_TOOLS.contains(&call.tool_name.as_str()) {
            None
        } else {
            self.call_context(&call.conversation_id)
                .await
                .ok()
                .map(|(project_dir, _)| project_dir)
        };
        let prepared = self
            .prepare_result(&current, outcome, &result, project_dir)
            .await?;
        if self.closed() {
            return Ok(());
        }
        let id = call.id.clone();
        self.unit(move |unit| {
            let Some(row) = store::tool_calls::get(unit.db, &id)? else {
                return Ok(());
            };
            if !owned(&row, &claim) {
                return Ok(());
            }
            let implementation = match plan_implementation(&row)? {
                Some(input) if outcome == "completed" => Some(unit.accept_input(input)?),
                _ => None,
            };
            let mut asset_ids = prepared.asset_ids;
            let mut seen: BTreeSet<String> = asset_ids.iter().cloned().collect();
            for asset in store::assets::list(unit.db, &row.conversation_id)? {
                if asset.tool_call_id.as_deref() == Some(&row.id)
                    && asset.event_id.is_none()
                    && asset.async_bash_id.is_none()
                    && seen.insert(asset.id.clone())
                {
                    asset_ids.push(asset.id);
                }
            }
            let user = row.origin == ToolCallOrigin::User;
            let arguments = if user {
                let mut arguments = Map::new();
                let command = row.arguments.get("command").cloned();
                arguments.insert("command".into(), command.unwrap_or_else(|| "".into()));
                if let Some(text @ Value::String(_)) = row.arguments.get("originalText") {
                    arguments.insert("originalText".into(), text.clone());
                }
                arguments
            } else {
                row.arguments.clone()
            };
            let llm = if !user {
                LlmRepresentation::ToolResult
            } else if row.arguments.get("includeInContext") == Some(&Value::Bool(false)) {
                LlmRepresentation::None
            } else {
                LlmRepresentation::User
            };
            let input_id = user
                .then(|| row.arguments.get("inputId").and_then(Value::as_str))
                .flatten()
                .map(str::to_owned);
            let interaction = serde_json::to_value(&row.interaction)?;
            let started = unit
                .engine
                .live()
                .started
                .get(&row.id)
                .cloned()
                .or_else(|| (row.state == ToolCallState::Running).then(|| row.updated_at.clone()));
            let mut payload = Map::new();
            let mut put = |key: &str, value: Value| {
                payload.insert(key.into(), value);
            };
            put("toolCallId", row.id.clone().into());
            put("providerCallId", row.provider_call_id.clone().into());
            put("toolName", row.tool_name.clone().into());
            put("arguments", arguments.into());
            put("origin", serde_json::to_value(row.origin)?);
            put("assistantEventId", row.assistant_event_id.clone().into());
            put("contentIndex", row.content_index.into());
            put("outcome", outcome.into());
            if let Some(started) = started {
                put("startedAt", started.into());
            }
            put("agentProjection", prepared.agent_projection.into());
            put("agentProjectionSnapshot", prepared.snapshot);
            put("userProjection", prepared.user);
            put(
                "supervision",
                if is_unadvertised(&row) {
                    Value::Null
                } else {
                    serde_json::to_value(&row.supervision)?
                },
            );
            put("interactionResolution", interaction["resolution"].clone());
            put(
                "resolutionRequestId",
                interaction["resolutionRequestId"].clone(),
            );
            put("assetIds", asset_ids.clone().into());
            let event = unit.append_event(
                &row.conversation_id,
                ConversationEventType::ToolCallResponse,
                llm,
                Some(row.turn_id.clone()),
                input_id,
                payload.into(),
            )?;
            store::assets::link_to_event(unit.db, &row.conversation_id, &asset_ids, &event.id)?;
            store::tool_calls::delete(unit.db, &row.id)?;
            if let Some(input) = &implementation {
                unit.announce_input(input)?;
            }
            let remaining =
                store::tool_calls::count_turn(unit.db, &row.conversation_id, &row.turn_id)?;
            let call_id = row.id.clone();
            let turn = (row.conversation_id.clone(), row.turn_id.clone());
            unit.memory(move |live| {
                live.started.remove(&call_id);
                live.captures.remove(&call_id);
                live.presented.remove(&call_id);
                if let Some(settled) = live.progress.remove(&call_id) {
                    settled.store(true, Ordering::Release);
                }
                if remaining == 0 {
                    for waiter in live.barriers.remove(&turn).into_iter().flatten() {
                        let _ = waiter.send(());
                    }
                }
            });
            unit.refresh(&row.conversation_id, true);
            unit.emit(Change::EventAppended {
                conversation_id: row.conversation_id.clone(),
                event,
            })?;
            unit.emit(Change::ToolCallChanged {
                conversation_id: row.conversation_id,
                tool_call: ToolCallChange::Removed { id: row.id },
            })
        })
        .await
    }

    /// Hands a backgrounded call's process to async bash and builds its final result.
    pub(super) async fn promote(
        &self,
        call: &ToolCall,
        working_directory: &str,
        process: Arc<dyn BackgroundProcess>,
        mut result: Value,
    ) -> Result<Value> {
        let mut details = result["details"].as_object().cloned().unwrap_or_default();
        let command = match call.arguments.get("command") {
            Some(Value::String(command)) => command.clone(),
            Some(Value::Null) | None => String::new(),
            Some(other) => nerve_compat::json::stringify_value(other),
        };
        let cwd = details
            .get("cwd")
            .and_then(Value::as_str)
            .unwrap_or(working_directory)
            .to_owned();
        let bash_id = self
            .adopt_command(&call.conversation_id, &call.id, command, cwd, process)
            .await?;
        let output = match result["content"].as_str() {
            Some(content) if utf16::len(content) > 0 => format!("\n{content}"),
            _ => String::new(),
        };
        let background = !matches!(
            details.get("backgroundStart"),
            None | Some(Value::Null | Value::Bool(false))
        );
        result["content"] = if background {
            format!("Started async bash {bash_id}.{output}")
        } else {
            format!(
                "Still running; continues as async bash {bash_id}. You will be notified on exit.{output}"
            )
        }
        .into();
        details.insert("asyncBashId".into(), bash_id.into());
        result["details"] = details.into();
        Ok(result)
    }
}

#[cfg(test)]
#[path = "tests/settlement.rs"]
mod tests;
