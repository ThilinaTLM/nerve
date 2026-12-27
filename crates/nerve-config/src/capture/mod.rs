//! Request captures: the configuration one model request is sent with, and the small reads
//! the engine makes. Captures stay in process memory. Port of
//! `scoped-agent-configuration.ts`.

mod tools;
mod turn;

use nerve_compat::fs_error::node_fs_error;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexMap;
use nerve_contracts::{CacheWarmingMode, ModelSelection, ThinkingLevel, ToolOutputClearingMode};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

pub use tools::{CHILD_BLOCKED_TOOLS, capability_for_tool, is_tool_enabled};
pub use turn::{SkillSources, TurnBuilder, TurnInput, TurnResources, TurnSettings};

use crate::agent::creation::require_ready;
use crate::agent::resolve::Resolved;
use crate::agent::service::{Captured, Effective, Layer};
use crate::error::{ConfigError, Result};
use crate::fence::{Counter, Fence};
use crate::ports::{
    ConversationFacts, ExecutorResources, ExecutorResourcesInput, RuntimeResources,
};

/// The configuration one model request is sent with.
#[derive(Debug, Clone)]
pub struct RequestCapture {
    pub id: String,
    pub model: ModelSelection,
    pub reasoning_level: ThinkingLevel,
    pub agent_profile: String,
    pub resources: TurnResources,
    pub fence: Fence,
}

/// What the tool calls of a request execute with.
#[derive(Debug, Clone)]
pub struct StoredCapture {
    pub conversation_id: String,
    /// Effective settings.
    pub settings: Value,
    pub extensions: Value,
    pub runtimes: RuntimeResources,
    pub project_id: String,
    pub generations: IndexMap<String, u64>,
}

#[derive(Debug, Clone)]
pub struct CompactionCapture {
    pub model: ModelSelection,
    pub reasoning_level: ThinkingLevel,
    pub settings: Value,
    pub cache_warming: CacheWarmingMode,
    pub tool_output_clearing: ToolOutputClearingMode,
    pub fence: Fence,
}

/// The engine's view of a conversation's stored row and context.
#[derive(Debug, Clone, Default)]
pub struct ConversationConfig {
    pub model: Option<ModelSelection>,
    pub reasoning_level: Option<ThinkingLevel>,
    pub permission_rule_set_id: String,
    pub agent_profile: String,
    pub instructions: Option<String>,
    pub system_prompt: Option<String>,
}

fn typed<T: DeserializeOwned>(value: &Value) -> Result<T> {
    serde_json::from_value(value.clone()).map_err(|error| ConfigError::msg(error.to_string()))
}

struct Available<'a> {
    resolution: &'a Resolved,
    sources: &'a [Layer],
    applied: Option<&'a Value>,
    context: &'a Value,
    missing: Vec<String>,
}

fn available(capture: &Captured) -> Result<Available<'_>> {
    let Effective::Available {
        resolution,
        sources,
        ..
    } = &capture.view
    else {
        return Err(ConfigError::msg("Agent configuration unavailable"));
    };
    let document = capture
        .view
        .conversation_document()
        .map(|layer| &layer.document)
        .filter(|document| document.get("appliedProfile").is_some())
        .ok_or_else(|| ConfigError::msg("Conversation JSON context unavailable"))?;
    Ok(Available {
        resolution,
        sources,
        applied: Some(&document["appliedProfile"]).filter(|profile| !profile.is_null()),
        context: &document["context"],
        missing: resolution
            .diagnostics
            .iter()
            .filter(|issue| issue.code == "missing-reference")
            .map(|issue| issue.pointer.clone())
            .collect(),
    })
}

fn profile_name(applied: Option<&Value>) -> String {
    applied
        .and_then(|profile| profile["name"].as_str())
        .unwrap_or("coding")
        .to_owned()
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// Extension settings ask for the engine's mode or `off` when disabled.
fn effective_mode<T: DeserializeOwned>(settings: &Value, enabled: bool, mode: &str) -> Result<T> {
    let enabled = settings["enabled"].as_bool().unwrap_or(enabled);
    let mode = if enabled {
        settings["mode"].as_str().unwrap_or(mode)
    } else {
        "off"
    };
    typed(&mode.into())
}

struct Inner {
    builder: TurnBuilder,
    conversations: Arc<dyn ConversationFacts>,
    executor: Arc<dyn ExecutorResources>,
    /// Raised when non-agent execution resources (accounts, credentials) change.
    resources: Counter,
    captures: Mutex<HashMap<String, Arc<StoredCapture>>>,
}

#[derive(Clone)]
pub struct Captures {
    inner: Arc<Inner>,
}

impl Captures {
    pub fn new(
        builder: TurnBuilder,
        conversations: Arc<dyn ConversationFacts>,
        executor: Arc<dyn ExecutorResources>,
        resources: Counter,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                builder,
                conversations,
                executor,
                resources,
                captures: Mutex::default(),
            }),
        }
    }

    fn directory(&self, id: &str) -> Result<String> {
        self.inner
            .conversations
            .working_directory(id)
            .ok_or_else(|| ConfigError::msg("Conversation not found"))
    }

    async fn effective(&self, id: &str) -> Result<Captured> {
        self.inner.builder.agents.capture_effective(id).await
    }

    pub async fn config(&self, id: &str) -> Result<ConversationConfig> {
        let capture = self.effective(id).await?;
        let view = available(&capture)?;
        let settings = &view.resolution.settings;
        let model = require_ready(view.resolution)?;
        Ok(ConversationConfig {
            model: Some(typed(&model)?),
            reasoning_level: Some(typed(&settings["reasoningLevel"])?),
            permission_rule_set_id: text(&settings["permissionRuleSetId"]).unwrap_or_default(),
            agent_profile: profile_name(view.applied),
            instructions: text(&view.context["instructions"]),
            system_prompt: text(&view.context["systemPrompt"]),
        })
    }

    /// The runtimes and extension settings tool calls run with.
    pub async fn execution(
        &self,
        conversation_id: Option<&str>,
        project_id: &str,
        cwd: &str,
        settings: &Value,
        force_python: bool,
    ) -> Result<(Value, RuntimeResources)> {
        let applied = match conversation_id {
            Some(id) => self
                .effective(id)
                .await?
                .view
                .conversation_document()
                .map(|layer| layer.document["appliedProfile"].clone()),
            None => None,
        };
        let context = crate::extensions::Context {
            child: false,
            project_id: Some(project_id.to_owned()),
            conversation_id: conversation_id.map(str::to_owned),
            applied_profile: applied,
        };
        let extensions = self
            .inner
            .builder
            .extensions
            .resolve(&context, crate::extensions::UpTo::Conversation)
            .await?
            .to_json();
        let python = &settings["tools"]["python_exec"];
        let runtimes = self
            .inner
            .executor
            .resolve(ExecutorResourcesInput {
                cwd,
                python: force_python || python["enabled"] == true,
                python_path: python["settings"]["interpreterPath"].as_str(),
                shell_path: settings["tools"]["bash"]["settings"]["shellPath"].as_str(),
            })
            .await
            .map_err(|error| ConfigError::msg(error.0))?;
        Ok((extensions, runtimes))
    }

    /// Captures a model request; `input` carries no context, which comes from the document.
    pub async fn request(&self, mut input: TurnInput) -> Result<RequestCapture> {
        let id = input
            .conversation_id
            .clone()
            .ok_or_else(|| ConfigError::msg("Request capture requires a conversation identity"))?;
        for _ in 0..16 {
            let capture = self.effective(&id).await?;
            let view = available(&capture)?;
            let settings = &view.resolution.settings;
            let model: ModelSelection = typed(&require_ready(view.resolution)?)?;
            let reasoning_level = typed(&settings["reasoningLevel"])?;
            let directory = self.directory(&id)?;
            input.working_directory.clone_from(&directory);
            input.instructions = text(&view.context["instructions"]);
            input.system_prompt = text(&view.context["systemPrompt"]);
            let resources_version = self.inner.resources.clone();
            let mut fence = capture.fence.clone();
            fence.watch(&resources_version);
            let (extensions, runtimes) = self
                .execution(Some(&id), &input.project_id, &directory, settings, false)
                .await?;
            let resources = self
                .inner
                .builder
                .build(
                    &input,
                    TurnSettings {
                        settings,
                        applied_profile: view.applied,
                        missing_references: &view.missing,
                    },
                )
                .await?;
            let conversations = self.inner.conversations.clone();
            let (seen, watched) = (directory, id.clone());
            fence.probe(move || conversations.working_directory(&watched) == Some(seen.clone()));
            if !fence.is_current() {
                continue;
            }
            let mut generations: IndexMap<String, u64> = view
                .sources
                .iter()
                .map(|layer| (format!("agent:{}", layer.path), layer.generation))
                .collect();
            generations.insert("resources".into(), self.inner.resources.get());
            let capture_id = crate::ids::create_id("capture");
            let stored = StoredCapture {
                conversation_id: id.clone(),
                settings: settings.clone(),
                extensions,
                runtimes,
                project_id: input.project_id.clone(),
                generations,
            };
            self.lock().insert(capture_id.clone(), Arc::new(stored));
            return Ok(RequestCapture {
                id: capture_id,
                model,
                reasoning_level,
                agent_profile: profile_name(view.applied),
                resources,
                fence,
            });
        }
        Err(ConfigError::msg(
            "Configuration keeps changing; retry the request",
        ))
    }

    /// The system prompt and tools of a conversation, or of a draft (no conversation id)
    /// with the profile and overrides it would be created with.
    pub async fn preview(
        &self,
        mut input: TurnInput,
        agent_profile: Option<(&str, &str)>,
        overrides: &Value,
        creation: &crate::agent::creation::Creation,
    ) -> Result<Value> {
        for _ in 0..3 {
            let (resources, resolution, fence) = match input.conversation_id.clone() {
                Some(id) => {
                    let capture = self.effective(&id).await?;
                    if let Effective::Unavailable { diagnostics, .. } = &capture.view {
                        return Ok(json!({"status": "unavailable", "diagnostics": diagnostics}));
                    }
                    let view = available(&capture)?;
                    input.working_directory = self.directory(&id)?;
                    input.instructions = text(&view.context["instructions"]);
                    input.system_prompt = text(&view.context["systemPrompt"]);
                    let turn = TurnSettings {
                        settings: &view.resolution.settings,
                        applied_profile: view.applied,
                        missing_references: &view.missing,
                    };
                    let resources = self.inner.builder.build(&input, turn).await?;
                    (resources, view.resolution.clone(), capture.fence.clone())
                }
                None => {
                    let draft = creation
                        .draft(&input.project_id, agent_profile, overrides)
                        .await?;
                    let missing: Vec<String> = draft
                        .resolved
                        .diagnostics
                        .iter()
                        .filter(|issue| issue.code == "missing-reference")
                        .map(|issue| issue.pointer.clone())
                        .collect();
                    let turn = TurnSettings {
                        settings: &draft.resolved.settings,
                        applied_profile: Some(&draft.applied),
                        missing_references: &missing,
                    };
                    let resources = self.inner.builder.build(&input, turn).await?;
                    (resources, draft.resolved, draft.fence)
                }
            };
            if fence.is_current() {
                return Ok(json!({
                    "status": "available",
                    "systemPrompt": resources.system_prompt,
                    "tools": resources.tools.iter().map(tool_json).collect::<Vec<_>>(),
                    "resolution": resolution.to_json(),
                }));
            }
        }
        Ok(json!({"status": "unavailable", "diagnostics": [{
            "scope": "project",
            "scopeId": input.project_id,
            "document": "agent",
            "path": "config/agent.json",
            "code": "dependencies-changing",
            "pointer": "",
            "affectedCapability": "preview",
            "recoveryChoices": ["retry"],
        }]}))
    }

    pub async fn compaction(&self, id: &str) -> Result<CompactionCapture> {
        let capture = self.effective(id).await?;
        let view = available(&capture)?;
        let settings = &view.resolution.settings;
        Ok(CompactionCapture {
            model: typed(&require_ready(view.resolution)?)?,
            reasoning_level: typed(&settings["reasoningLevel"])?,
            settings: settings["compaction"].clone(),
            cache_warming: effective_mode(&settings["cacheWarming"], true, "streaming")?,
            tool_output_clearing: effective_mode(
                &settings["toolOutputClearing"],
                false,
                "balanced",
            )?,
            fence: capture.fence.clone(),
        })
    }

    /// `settings.retry` of the conversation.
    pub async fn retry(&self, id: &str) -> Result<Value> {
        for _ in 0..16 {
            let capture = self.effective(id).await?;
            let view = available(&capture)?;
            if capture.fence.is_current() {
                return Ok(view.resolution.settings["retry"].clone());
            }
        }
        Err(ConfigError::msg("Configuration keeps changing"))
    }

    /// The profile an approved plan switches to: what the request that presented the plan
    /// was sent with, or without one (a recovered call) the current settings.
    pub async fn plan_approval_profile(
        &self,
        conversation_id: &str,
        capture_id: Option<&str>,
    ) -> Result<String> {
        let settings = match capture_id {
            Some(id) => self
                .get(id)
                .filter(|capture| capture.conversation_id == conversation_id)
                .ok_or_else(|| ConfigError::msg("Plan request configuration capture unavailable"))?
                .settings
                .clone(),
            None => {
                let capture = self.effective(conversation_id).await?;
                available(&capture)?.resolution.settings.clone()
            }
        };
        let profile = &settings["tools"]["plan_present"]["settings"]["approvalProfile"];
        Ok(profile.as_str().unwrap_or("coding").to_owned())
    }

    /// The plan file as the tool names it. The permission check is on `plan_present`.
    pub async fn read_plan(&self, path: &str, cancel: &CancellationToken) -> Result<String> {
        tokio::select! {
            () = cancel.cancelled() => Err(ConfigError::msg("This operation was aborted")),
            bytes = tokio::fs::read(path) => {
                // The model reads this message: Node's wording, as the reference has it.
                let bytes = bytes.map_err(|error| {
                    let directory = error.kind() == std::io::ErrorKind::IsADirectory;
                    let (call, path) = if directory { ("read", None) } else { ("open", Some(path)) };
                    ConfigError::msg(node_fs_error(&error, call, path, None))
                })?;
                Ok(nerve_compat::text::decode_utf8(&bytes).into_owned())
            }
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<StoredCapture>>> {
        self.inner
            .captures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Callers check the conversation. Never a permission authority.
    pub fn get(&self, capture_id: &str) -> Option<Arc<StoredCapture>> {
        self.lock().get(capture_id).cloned()
    }

    pub fn release(&self, capture_id: &str) {
        self.lock().remove(capture_id);
    }
}

fn tool_json(tool: &crate::ports::ToolSpec) -> Value {
    json!({
        "name": tool.name,
        "label": tool.label,
        "description": tool.description,
        "parameters": tool.parameters,
    })
}

#[cfg(test)]
#[path = "tests/capture.rs"]
mod tests;
