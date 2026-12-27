//! The engine's `Configuration` and `Delegation` over `nerve-config`'s captures,
//! creation and profile transitions.

use nerve_compat::json::WholeNumber as _;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::agent::creation::{Creation, CreationRequest};
use nerve_config::agent::service::AgentService;
use nerve_config::agent::transitions::{ProfileTransitions, Transition};
use nerve_config::capture::{Captures, SkillSources, TurnInput};
use nerve_config::ports::ToolSpec as ConfigTool;
use nerve_config::store::Expected;
use nerve_contracts::{
    ConversationConfig, ConversationSetAgentProfileResult, LeadSettingsOverrides,
};
use nerve_core::ports::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::facts::Facts;

pub struct AgentConfiguration {
    pub captures: Captures,
    pub creation: Creation,
    pub transitions: ProfileTransitions,
    pub agents: AgentService,
    pub facts: Arc<Facts>,
    pub skills: SkillSources,
}

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError::new(error.to_string())
}

fn typed<T: DeserializeOwned>(value: Value) -> PortResult<T> {
    serde_json::from_value(value).map_err(failed)
}

fn value(value: &impl Serialize) -> PortResult<Value> {
    serde_json::to_value(value).map_err(failed)
}

fn offered(tools: Vec<ToolSpec>) -> Vec<ConfigTool> {
    tools
        .into_iter()
        .map(|tool| ConfigTool {
            name: tool.name,
            label: tool.label,
            description: tool.description,
            parameters: tool.parameters,
            extension_id: None,
        })
        .collect()
}

fn advertised(tools: Vec<ConfigTool>) -> Vec<ToolSpec> {
    tools
        .into_iter()
        .map(|tool| ToolSpec {
            name: tool.name,
            label: tool.label,
            description: tool.description,
            parameters: tool.parameters,
        })
        .collect()
}

fn overrides(overrides: Option<&LeadSettingsOverrides>) -> PortResult<Value> {
    overrides.map_or(Ok(Value::Null), value)
}

impl AgentConfiguration {
    /// Projects and working directories are answered from memory.
    async fn refresh(&self) -> PortResult<()> {
        self.facts.refresh().await.map_err(failed)
    }

    fn request_of(input: &CreateConversation) -> PortResult<CreationRequest> {
        Ok(CreationRequest {
            project_id: input.project_id.clone(),
            parent_id: input.parent_conversation_id.clone(),
            agent_profile: input
                .agent_profile
                .as_ref()
                .map(|target| (target.name.clone(), target.digest.clone())),
            overrides: overrides(input.overrides.as_ref())?,
            instructions: input.context.instructions.clone().flatten(),
            system_prompt: input.context.system_prompt.clone().flatten(),
            working_directory: input.working_directory.clone(),
            application: input.application.clone(),
        })
    }
}

#[async_trait]
impl Configuration for AgentConfiguration {
    async fn capture_request(
        &self,
        input: RequestInput,
        cancel: CancellationToken,
    ) -> PortResult<RequestCapture> {
        self.refresh().await?;
        let turn = TurnInput {
            conversation_id: Some(input.config.conversation_id.clone()),
            project_id: input.conversation.project_id.clone(),
            child: input.conversation.parent_conversation_id.is_some(),
            project_dir: input.project_dir.into(),
            core_tools: offered(input.core_tools),
            ..TurnInput::default()
        };
        let captured = tokio::select! {
            () = cancel.cancelled() => return Err(failed("This operation was aborted")),
            captured = self.captures.request(turn) => captured.map_err(failed)?,
        };
        let fence = captured.fence;
        Ok(RequestCapture {
            id: captured.id,
            model: captured.model,
            reasoning_level: captured.reasoning_level,
            agent_profile: captured.agent_profile,
            system_prompt: captured.resources.system_prompt,
            tools: advertised(captured.resources.tools),
            is_current: Arc::new(move || fence.is_current()),
        })
    }

    fn release(&self, capture_id: &str) {
        self.captures.release(capture_id);
    }

    async fn capture_preview(&self, input: PreviewInput) -> PortResult<Value> {
        self.refresh().await?;
        let saved = input.conversation.id.clone();
        let saved = saved.filter(|id| self.facts.working_directory_of(id).is_some());
        let turn = TurnInput {
            conversation_id: saved,
            project_id: input.conversation.project_id.clone(),
            child: input.conversation.parent_conversation_id.is_some(),
            project_dir: input.project_dir.into(),
            working_directory: input.working_directory,
            system_prompt: input.context.system_prompt.flatten(),
            instructions: input.context.instructions.flatten(),
            core_tools: offered(input.core_tools),
            ..TurnInput::default()
        };
        let profile = input.agent_profile.as_ref();
        let profile = profile.map(|target| (target.name.as_str(), target.digest.as_str()));
        let overrides = overrides(input.overrides.as_ref())?;
        self.captures
            .preview(turn, profile, &overrides, &self.creation)
            .await
            .map_err(failed)
    }

    async fn capture_compaction(&self, conversation_id: &str) -> PortResult<CompactionCapture> {
        self.refresh().await?;
        let captured = self.captures.compaction(conversation_id).await;
        let captured = captured.map_err(failed)?;
        let fence = captured.fence;
        Ok(CompactionCapture {
            model: captured.model,
            reasoning_level: captured.reasoning_level,
            settings: captured.settings,
            cache_warming: captured.cache_warming,
            tool_output_clearing: captured.tool_output_clearing,
            is_current: Arc::new(move || fence.is_current()),
        })
    }

    async fn capture_retry(&self, conversation_id: &str) -> PortResult<RetryPreferences> {
        self.refresh().await?;
        let retry = self.captures.retry(conversation_id).await.map_err(failed)?;
        Ok(RetryPreferences {
            enabled: retry["enabled"].as_bool().unwrap_or(true),
            max_retries: retry["maxRetries"].whole_u64().unwrap_or(0) as u32,
            base_delay_ms: retry["baseDelayMs"].whole_u64().unwrap_or(0),
        })
    }

    async fn resolve_config(&self, context: ContextRow) -> PortResult<ConversationConfig> {
        self.refresh().await?;
        let config = self.captures.config(&context.conversation_id).await;
        let config = config.map_err(failed)?;
        typed(json!({
            "conversationId": context.conversation_id,
            "model": config.model,
            "reasoningLevel": config.reasoning_level,
            "permissionRuleSetId": config.permission_rule_set_id,
            "agentProfile": config.agent_profile,
            "systemPrompt": config.system_prompt,
            "instructions": config.instructions,
            "workingDirectory": context.working_directory,
        }))
    }

    async fn prepare_creation(&self, input: &CreateConversation) -> PortResult<CreationDefaults> {
        self.refresh().await?;
        let request = Self::request_of(input)?;
        let prepared = self.creation.prepare(&request).await.map_err(failed)?;
        Ok(CreationDefaults {
            working_directory: typed(prepared["workingDirectory"].clone())?,
        })
    }

    async fn initialize_conversation(
        &self,
        id: &str,
        input: &CreateConversation,
    ) -> PortResult<()> {
        self.refresh().await?;
        let request = Self::request_of(input)?;
        self.creation.initialize(id, &request).await.map_err(failed)
    }

    async fn copy_conversation_configuration(
        &self,
        source_id: &str,
        fork_id: &str,
    ) -> PortResult<()> {
        let copied = self.creation.copy_documents(source_id, fork_id).await;
        copied.map_err(failed)
    }

    async fn configure_context(&self, id: &str, patch: &ContextPatch) -> PortResult<()> {
        self.refresh().await?;
        let mut fields = serde_json::Map::new();
        if let Some(prompt) = &patch.system_prompt {
            fields.insert("systemPrompt".into(), value(prompt)?);
        }
        if let Some(instructions) = &patch.instructions {
            fields.insert("instructions".into(), value(instructions)?);
        }
        let configured = self.agents.configure_context(id, &fields.into()).await;
        configured.map_err(failed)
    }

    fn summary(&self, id: &str) -> SummaryFields {
        let summary = self.agents.summary(id);
        let field = |name: &str| summary.get(name).cloned().unwrap_or_default();
        SummaryFields {
            model: serde_json::from_value(field("model")).ok(),
            reasoning_level: serde_json::from_value(field("reasoningLevel")).ok(),
            permission_rule_set_id: serde_json::from_value(field("permissionRuleSetId")).ok(),
            agent_profile: serde_json::from_value(field("agentProfile")).ok(),
        }
    }

    async fn profile_preview(&self, id: &str, profile: &str) -> PortResult<Value> {
        self.refresh().await?;
        Ok(self.transitions.preview(id, profile).await)
    }

    async fn profile_apply(
        &self,
        input: ProfileApply,
    ) -> PortResult<ConversationSetAgentProfileResult> {
        self.refresh().await?;
        let confirmed = &input.confirmation;
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let mut choices = serde_json::Map::new();
        for key in ["model", "reasoningLevel"] {
            if let Some(chosen) = confirmed.get(key) {
                choices.insert(key.into(), chosen.clone());
            }
        }
        let transition = Transition {
            conversation_id: input.conversation_id.clone(),
            target_name: text(&confirmed["targetProfile"]["name"]),
            target_digest: text(&confirmed["targetProfile"]["digest"]),
            expected: Expected {
                revision: confirmed["expectedRevision"]
                    .whole_u64()
                    .unwrap_or_default(),
                digest: text(&confirmed["expectedDigest"]),
            },
            plan_approval: input.plan_tool_call_id.is_some(),
            reapply: confirmed["action"] == "reapply",
            choices: choices.into(),
        };
        let applied = self.transitions.apply(&transition).await;
        typed(applied.map_err(failed)?)
    }

    async fn plan_approval_profile(
        &self,
        conversation_id: &str,
        capture_id: Option<&str>,
    ) -> PortResult<String> {
        self.refresh().await?;
        let profile = self
            .captures
            .plan_approval_profile(conversation_id, capture_id)
            .await;
        profile.map_err(failed)
    }

    async fn read_plan(
        &self,
        _conversation_id: &str,
        path: &str,
        cancel: CancellationToken,
    ) -> PortResult<String> {
        let plan = self.captures.read_plan(path, &cancel).await;
        plan.map_err(failed)
    }
}

#[async_trait]
impl Delegation for AgentConfiguration {
    async fn usable_profiles(&self, parent_id: &str) -> PortResult<Vec<String>> {
        self.refresh().await?;
        let usable = self.creation.usable_profiles(parent_id).await;
        usable.map_err(failed)
    }

    async fn resolve_profile(&self, parent_id: &str, profile: &str) -> PortResult<ResolvedProfile> {
        self.refresh().await?;
        let application = self.creation.resolve_profile(parent_id, profile).await;
        Ok(ResolvedProfile {
            name: profile.to_owned(),
            application: application.map_err(failed)?,
        })
    }
}
