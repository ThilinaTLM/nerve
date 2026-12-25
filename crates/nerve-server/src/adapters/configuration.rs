//! Stand-in until area 04 implements the engine's `Configuration`: one fixed
//! model, a short system prompt and the `read` tool.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::{
    CacheWarmingMode, ConversationConfig, ConversationSetAgentProfileResult, ModelSelection,
    ThinkingLevel, ToolOutputClearingMode,
};
use nerve_core::ports::*;
use nerve_tools::catalog::{Catalog, ToolDefinition};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// The model real tests use.
fn model() -> ModelSelection {
    ModelSelection {
        provider: "opencode-go".to_owned(),
        model_id: "hy4-flash".to_owned(),
    }
}

const SYSTEM_PROMPT: &str = "You are a coding assistant. Use the tools to look at files \
of the project before you answer questions about them.";
const PROFILE: &str = "coding";
pub const RULE_SET: &str = "supervised";

const TOOLS: [&str; 10] = [
    "read",
    "write",
    "edit",
    "grep",
    "find",
    "ls",
    "bash",
    "async_bash",
    "python_exec",
    "web_fetch",
];

fn spec(definition: &ToolDefinition) -> ToolSpec {
    ToolSpec {
        name: definition.name.clone(),
        label: definition.label.clone(),
        description: definition.description.clone(),
        parameters: serde_json::from_str(definition.parameters.get()).unwrap_or_default(),
    }
}

pub struct SkeletonConfiguration {
    pub catalog: Arc<Catalog>,
}

fn unavailable<T>() -> PortResult<T> {
    Err(PortError::new(
        "Configuration is not available in this build.",
    ))
}

#[async_trait]
impl Configuration for SkeletonConfiguration {
    async fn capture_request(
        &self,
        input: RequestInput,
        _cancel: CancellationToken,
    ) -> PortResult<RequestCapture> {
        let mut tools = input.core_tools;
        for name in TOOLS {
            if !tools.iter().any(|tool| tool.name == name) {
                tools.extend(
                    self.catalog
                        .definition(name, None)
                        .map(|definition| spec(&definition)),
                );
            }
        }
        Ok(RequestCapture {
            id: "skeleton".to_owned(),
            model: model(),
            reasoning_level: ThinkingLevel::Off,
            agent_profile: PROFILE.to_owned(),
            system_prompt: format!("{SYSTEM_PROMPT}\nProject directory: {}", input.project_dir),
            tools,
            is_current: Arc::new(|| true),
        })
    }

    async fn capture_preview(&self, _input: PreviewInput) -> PortResult<Value> {
        unavailable()
    }

    async fn capture_compaction(&self, _id: &str) -> PortResult<CompactionCapture> {
        Ok(CompactionCapture {
            model: model(),
            reasoning_level: ThinkingLevel::Off,
            settings: json!({ "auto": true, "profile": "balanced" }),
            cache_warming: CacheWarmingMode::Off,
            tool_output_clearing: ToolOutputClearingMode::Off,
            is_current: Arc::new(|| true),
        })
    }

    async fn capture_retry(&self, _id: &str) -> PortResult<RetryPreferences> {
        Ok(RetryPreferences {
            enabled: true,
            max_retries: 2,
            base_delay_ms: 2000,
        })
    }

    async fn resolve_config(&self, context: ContextRow) -> PortResult<ConversationConfig> {
        serde_json::from_value(json!({
            "conversationId": context.conversation_id,
            "model": model(),
            "reasoningLevel": "off",
            "systemPrompt": null,
            "instructions": null,
            "permissionRuleSetId": RULE_SET,
            "agentProfile": PROFILE,
            "workingDirectory": context.working_directory,
        }))
        .map_err(|error| PortError::new(error.to_string()))
    }

    async fn prepare_creation(&self, input: &CreateConversation) -> PortResult<CreationDefaults> {
        Ok(CreationDefaults {
            working_directory: input.working_directory.clone().unwrap_or_default(),
        })
    }

    async fn initialize_conversation(
        &self,
        _id: &str,
        _input: &CreateConversation,
    ) -> PortResult<()> {
        Ok(())
    }

    async fn copy_conversation_configuration(&self, _from: &str, _to: &str) -> PortResult<()> {
        Ok(())
    }

    async fn configure_context(&self, _id: &str, _patch: &ContextPatch) -> PortResult<()> {
        Ok(())
    }

    async fn profile_preview(&self, _id: &str, _profile: &str) -> PortResult<Value> {
        unavailable()
    }

    async fn profile_apply(
        &self,
        _input: ProfileApply,
    ) -> PortResult<ConversationSetAgentProfileResult> {
        unavailable()
    }

    async fn plan_approval_profile(&self, _id: &str, _capture: Option<&str>) -> PortResult<String> {
        Ok(PROFILE.to_owned())
    }

    async fn read_plan(
        &self,
        _id: &str,
        _path: &str,
        _cancel: CancellationToken,
    ) -> PortResult<String> {
        unavailable()
    }
}
