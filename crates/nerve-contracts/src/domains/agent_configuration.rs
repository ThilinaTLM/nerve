#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileTarget {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub digest: ::std::string::String,
}

string_enum!(PlanReviewResolutionApproveKind {
    PlanReview = "plan_review",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ImplementationChoicesModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ImplementationChoices {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ImplementationChoicesModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileConfirmation {
    #[serde(rename = "targetProfile")]
    pub target_profile: ProfileTarget,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: u64,
    #[serde(rename = "expectedDigest")]
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub expected_digest: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "transitionId")]
    pub transition_id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub choices: ::std::option::Option<ImplementationChoices>,
}

string_enum!(PlanReviewResolutionRejectKind {
    PlanReview = "plan_review",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "decision")]
pub enum PlanReviewResolution {
    #[contract(strict)]
    #[contract(tag_at = 1)]
    #[serde(rename = "approve")]
    Approve {
        kind: PlanReviewResolutionApproveKind,
        confirmation: ProfileConfirmation,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        feedback: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict)]
    #[contract(tag_at = 1)]
    #[serde(rename = "reject")]
    Reject {
        kind: PlanReviewResolutionRejectKind,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        feedback: ::std::option::Option<::std::string::String>,
    },
}

string_enum!(ConfigurationDiagnosticRecoveryChoicesItem {
    Retry = "retry",
    Reload = "reload",
    Repair = "repair",
    Reset = "reset",
    Upgrade = "upgrade",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationDiagnostic {
    pub scope: ConversationScope,
    #[serde(
        rename = "scopeId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub scope_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub document: ::std::string::String,
    pub path: ::std::string::String,
    #[contract(int)]
    #[serde(
        rename = "schemaVersion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub schema_version: ::std::option::Option<i64>,
    #[contract(len(min = 1))]
    pub code: ::std::string::String,
    pub pointer: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(rename = "affectedCapability")]
    pub affected_capability: ::std::string::String,
    #[serde(rename = "recoveryChoices")]
    pub recovery_choices: ::std::vec::Vec<ConfigurationDiagnosticRecoveryChoicesItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadSettingsOverridesModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(LeadSettingsOverridesCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadSettingsOverridesCompaction {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auto: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<LeadSettingsOverridesCompactionProfile>,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(
        rename = "customTriggerPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub custom_trigger_percent: ::std::option::Option<u64>,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadSettingsOverridesRetry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "maxRetries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_retries: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "baseDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_delay_ms: ::std::option::Option<u64>,
}

string_enum!(LeadSettingsOverridesCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadSettingsOverridesCacheWarming {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<LeadSettingsOverridesCacheWarmingMode>,
}

string_enum!(LeadSettingsOverridesToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadSettingsOverridesToolOutputClearing {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<LeadSettingsOverridesToolOutputClearingMode>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadSettingsOverridesToolsPythonExecSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct LeadSettingsOverridesToolsPythonExec {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<LeadSettingsOverridesToolsPythonExecSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadSettingsOverridesToolsWebSearch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadSettingsOverridesToolsQuickScript {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadSettingsOverridesToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadSettingsOverridesToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct LeadSettingsOverridesToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "autoPromotion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub auto_promotion: ::std::option::Option<LeadSettingsOverridesToolsBashSettingsAutoPromotion>,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(
        rename = "maxTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_timeout_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadSettingsOverridesToolsBash {
    pub settings: LeadSettingsOverridesToolsBashSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct LeadSettingsOverridesToolsPlanPresentSettings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "approvalProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub approval_profile: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct LeadSettingsOverridesToolsPlanPresent {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<LeadSettingsOverridesToolsPlanPresentSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadSettingsOverridesToolsSubagents {
    pub enabled: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadSettingsOverridesTools {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub python_exec: ::std::option::Option<LeadSettingsOverridesToolsPythonExec>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_search: ::std::option::Option<LeadSettingsOverridesToolsWebSearch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<LeadSettingsOverridesToolsQuickScript>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_fetch: ::std::option::Option<LeadSettingsOverridesToolsWebFetch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bash: ::std::option::Option<LeadSettingsOverridesToolsBash>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub plan_present: ::std::option::Option<LeadSettingsOverridesToolsPlanPresent>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<LeadSettingsOverridesToolsSubagents>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadSettingsOverridesSkillsDefaults {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<bool>,
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<bool>,
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct LeadSettingsOverridesSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<LeadSettingsOverridesSkillsDefaults>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct LeadSettingsOverridesMcpServers {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<bool>,
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadSettingsOverridesSubagentsValueModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct LeadSettingsOverridesSubagentsValue {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<LeadSettingsOverridesSubagentsValueModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct LeadSettingsOverrides {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<LeadSettingsOverridesModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub compaction: ::std::option::Option<LeadSettingsOverridesCompaction>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<LeadSettingsOverridesRetry>,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<LeadSettingsOverridesCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing: ::std::option::Option<LeadSettingsOverridesToolOutputClearing>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<LeadSettingsOverridesTools>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skills: ::std::option::Option<LeadSettingsOverridesSkills>,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<LeadSettingsOverridesMcpServers>,
    #[contract(keys(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    ))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<crate::Record<LeadSettingsOverridesSubagentsValue>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "scope")]
pub enum AgentScope {
    #[contract(strict)]
    #[serde(rename = "user")]
    User,
    #[contract(strict)]
    #[serde(rename = "project")]
    Project {
        #[contract(len(min = 1))]
        #[serde(rename = "projectId")]
        project_id: ::std::string::String,
    },
    #[contract(strict)]
    #[serde(rename = "conversation")]
    Conversation {
        #[contract(len(min = 1))]
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationGetParams {
    pub scope: AgentScope,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationDocumentSource {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub digest: ::std::string::String,
    pub scope: AgentScope,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum AgentConfigurationGetResult {
    #[contract(strict)]
    #[serde(rename = "available")]
    Available {
        source: ConfigurationDocumentSource,
        overrides: LeadSettingsOverrides,
        inherited: LeadSettingsOverrides,
        #[serde(
            rename = "trustState",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trust_state: ::std::option::Option<TrustState>,
    },
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "agent::settings_mutation")]
pub struct AgentConfigurationSaveParams {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: u64,
    #[serde(rename = "expectedDigest")]
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub expected_digest: ::std::string::String,
    pub changes: LeadSettingsOverrides,
    #[contract(each(regex = r#"^\/overrides(?:\/(?:[^~/]|~[01])*)+$"#))]
    pub resets: ::std::vec::Vec<::std::string::String>,
    pub scope: AgentScope,
}

string_enum!(AgentConfigurationSaveResultVariant0Status {
    Saved = "saved",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationSaveResultVariant0 {
    pub status: AgentConfigurationSaveResultVariant0Status,
    pub source: ConfigurationDocumentSource,
    pub overrides: LeadSettingsOverrides,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationVersion {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub digest: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum ConfigurationMutationFailure {
    #[contract(strict)]
    #[serde(rename = "conflict")]
    Conflict {
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        current: ::std::option::Option<ConfigurationVersion>,
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
    #[contract(strict)]
    #[serde(rename = "invalid")]
    Invalid {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AgentConfigurationSaveResult {
    Variant0(AgentConfigurationSaveResultVariant0),
    Variant1(ConfigurationMutationFailure),
}
impl ::std::convert::From<AgentConfigurationSaveResultVariant0> for AgentConfigurationSaveResult {
    fn from(value: AgentConfigurationSaveResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConfigurationMutationFailure> for AgentConfigurationSaveResult {
    fn from(value: ConfigurationMutationFailure) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationGetEffectiveParams {
    #[contract(len(min = 1))]
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
}

string_enum!(AgentConfigurationGetEffectiveResultAvailableRole {
    Lead = "lead",
    Child = "child",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(AppliedProfileRecommendationsCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsCompaction {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auto: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<AppliedProfileRecommendationsCompactionProfile>,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(
        rename = "customTriggerPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub custom_trigger_percent: ::std::option::Option<u64>,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsRetry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "maxRetries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_retries: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "baseDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_delay_ms: ::std::option::Option<u64>,
}

string_enum!(AppliedProfileRecommendationsCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsCacheWarming {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<AppliedProfileRecommendationsCacheWarmingMode>,
}

string_enum!(AppliedProfileRecommendationsToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsToolOutputClearing {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<AppliedProfileRecommendationsToolOutputClearingMode>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsToolsPythonExecSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct AppliedProfileRecommendationsToolsPythonExec {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<AppliedProfileRecommendationsToolsPythonExecSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsToolsWebSearch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsToolsQuickScript {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AppliedProfileRecommendationsToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "autoPromotion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub auto_promotion:
        ::std::option::Option<AppliedProfileRecommendationsToolsBashSettingsAutoPromotion>,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(
        rename = "maxTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_timeout_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsToolsBash {
    pub settings: AppliedProfileRecommendationsToolsBashSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AppliedProfileRecommendationsToolsPlanPresentSettings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "approvalProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub approval_profile: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct AppliedProfileRecommendationsToolsPlanPresent {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<AppliedProfileRecommendationsToolsPlanPresentSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsToolsSubagents {
    pub enabled: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsTools {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub python_exec: ::std::option::Option<AppliedProfileRecommendationsToolsPythonExec>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_search: ::std::option::Option<AppliedProfileRecommendationsToolsWebSearch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<AppliedProfileRecommendationsToolsQuickScript>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_fetch: ::std::option::Option<AppliedProfileRecommendationsToolsWebFetch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bash: ::std::option::Option<AppliedProfileRecommendationsToolsBash>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub plan_present: ::std::option::Option<AppliedProfileRecommendationsToolsPlanPresent>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<AppliedProfileRecommendationsToolsSubagents>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsMcpServers {
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRecommendationsSubagentsValueModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AppliedProfileRecommendationsSubagentsValue {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<AppliedProfileRecommendationsSubagentsValueModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AppliedProfileRecommendations {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<AppliedProfileRecommendationsModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub compaction: ::std::option::Option<AppliedProfileRecommendationsCompaction>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<AppliedProfileRecommendationsRetry>,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<AppliedProfileRecommendationsCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing:
        ::std::option::Option<AppliedProfileRecommendationsToolOutputClearing>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<AppliedProfileRecommendationsTools>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skills: ::std::option::Option<AppliedProfileRecommendationsSkills>,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<AppliedProfileRecommendationsMcpServers>,
    #[contract(keys(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    ))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents:
        ::std::option::Option<crate::Record<AppliedProfileRecommendationsSubagentsValue>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRequirementsModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(AppliedProfileRequirementsCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRequirementsCompaction {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auto: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<AppliedProfileRequirementsCompactionProfile>,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(
        rename = "customTriggerPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub custom_trigger_percent: ::std::option::Option<u64>,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRequirementsRetry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "maxRetries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_retries: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "baseDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_delay_ms: ::std::option::Option<u64>,
}

string_enum!(AppliedProfileRequirementsCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRequirementsCacheWarming {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<AppliedProfileRequirementsCacheWarmingMode>,
}

string_enum!(AppliedProfileRequirementsToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRequirementsToolOutputClearing {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<AppliedProfileRequirementsToolOutputClearingMode>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRequirementsToolsPythonExecSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct AppliedProfileRequirementsToolsPythonExec {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<AppliedProfileRequirementsToolsPythonExecSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRequirementsToolsWebSearch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRequirementsToolsQuickScript {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRequirementsToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRequirementsToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AppliedProfileRequirementsToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "autoPromotion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub auto_promotion:
        ::std::option::Option<AppliedProfileRequirementsToolsBashSettingsAutoPromotion>,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(
        rename = "maxTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_timeout_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRequirementsToolsBash {
    pub settings: AppliedProfileRequirementsToolsBashSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AppliedProfileRequirementsToolsPlanPresentSettings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "approvalProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub approval_profile: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct AppliedProfileRequirementsToolsPlanPresent {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<AppliedProfileRequirementsToolsPlanPresentSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRequirementsToolsSubagents {
    pub enabled: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AppliedProfileRequirementsTools {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub python_exec: ::std::option::Option<AppliedProfileRequirementsToolsPythonExec>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_search: ::std::option::Option<AppliedProfileRequirementsToolsWebSearch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<AppliedProfileRequirementsToolsQuickScript>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_fetch: ::std::option::Option<AppliedProfileRequirementsToolsWebFetch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bash: ::std::option::Option<AppliedProfileRequirementsToolsBash>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub plan_present: ::std::option::Option<AppliedProfileRequirementsToolsPlanPresent>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<AppliedProfileRequirementsToolsSubagents>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AppliedProfileRequirementsSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AppliedProfileRequirementsMcpServers {
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AppliedProfileRequirementsSubagentsValueModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AppliedProfileRequirementsSubagentsValue {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<AppliedProfileRequirementsSubagentsValueModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AppliedProfileRequirements {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<AppliedProfileRequirementsModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub compaction: ::std::option::Option<AppliedProfileRequirementsCompaction>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<AppliedProfileRequirementsRetry>,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<AppliedProfileRequirementsCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing: ::std::option::Option<AppliedProfileRequirementsToolOutputClearing>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<AppliedProfileRequirementsTools>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skills: ::std::option::Option<AppliedProfileRequirementsSkills>,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<AppliedProfileRequirementsMcpServers>,
    #[contract(keys(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    ))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<crate::Record<AppliedProfileRequirementsSubagentsValue>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "agent::profile_overlap")]
pub struct AppliedProfile {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
    pub source: Source,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(rename = "sourceDigest")]
    pub source_digest: ::std::string::String,
    #[contract(check = "agent::instructions")]
    pub instructions: ::std::string::String,
    pub recommendations: AppliedProfileRecommendations,
    pub requirements: AppliedProfileRequirements,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub extensions: ::std::option::Option<ProfileExtensions>,
}

string_enum!(ConfigurationSource {
    Builtin = "builtin",
    User = "user",
    Project = "project",
    Process = "process",
    Recommendation = "recommendation",
    Conversation = "conversation",
    Requirement = "requirement",
    Frozen = "frozen",
    Launch = "launch",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "agent::field_provenance")]
pub struct FieldProvenance {
    pub source: ConfigurationSource,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub adjusted: ::std::option::Option<bool>,
}

string_enum!(ResolutionDiagnosticCode {
    ModelRequired = "model-required",
    ReasoningAdjusted = "reasoning-adjusted",
    UnsupportedReasoning = "unsupported-reasoning",
    MissingReference = "missing-reference",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ResolutionDiagnostic {
    pub code: ResolutionDiagnosticCode,
    pub pointer: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentResolution {
    pub settings: LeadSettingsOverrides,
    #[contract(keys(regex = "^/(?:[^~]|~[01])*$"))]
    pub provenance: crate::Record<FieldProvenance>,
    pub diagnostics: ::std::vec::Vec<ResolutionDiagnostic>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum AgentConfigurationGetEffectiveResult {
    #[contract(strict)]
    #[serde(rename = "available")]
    Available {
        #[contract(len(min = 1))]
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        role: AgentConfigurationGetEffectiveResultAvailableRole,
        #[serde(rename = "appliedProfile")]
        applied_profile: ::std::option::Option<AppliedProfile>,
        resolution: AgentResolution,
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
        sources: ::std::vec::Vec<ConfigurationDocumentSource>,
    },
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
        #[contract(len(min = 1))]
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationResolveProjectParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(
        rename = "agentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_profile: ::std::option::Option<ProfileTarget>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub overrides: ::std::option::Option<LeadSettingsOverrides>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum AgentConfigurationResolveProjectResult {
    #[contract(strict)]
    #[serde(rename = "available")]
    Available {
        #[serde(rename = "appliedProfile")]
        applied_profile: AppliedProfile,
        resolution: AgentResolution,
        inherited: LeadSettingsOverrides,
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "scope")]
pub enum PreferenceScope {
    #[contract(strict)]
    #[serde(rename = "user")]
    User,
    #[contract(strict)]
    #[serde(rename = "project")]
    Project {
        #[contract(len(min = 1))]
        #[serde(rename = "projectId")]
        project_id: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsGetParams {
    pub scope: PreferenceScope,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsGetResultAvailableSource {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub digest: ::std::string::String,
    pub scope: PreferenceScope,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsGetResultAvailableOverridesScopedModelsItem {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConversationDefaultsGetResultAvailableOverrides {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "defaultAgentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_agent_profile: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "scopedModels",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub scoped_models: ::std::option::Option<
        ::std::vec::Vec<ConversationDefaultsGetResultAvailableOverridesScopedModelsItem>,
    >,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsGetResultAvailableInheritedScopedModelsItem {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConversationDefaultsGetResultAvailableInherited {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "defaultAgentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_agent_profile: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "scopedModels",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub scoped_models: ::std::option::Option<
        ::std::vec::Vec<ConversationDefaultsGetResultAvailableInheritedScopedModelsItem>,
    >,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsGetResultAvailableEffectiveScopedModelsItem {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsGetResultAvailableEffective {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(rename = "defaultAgentProfile")]
    pub default_agent_profile: ::std::string::String,
    #[serde(
        rename = "scopedModels",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub scoped_models: ::std::option::Option<
        ::std::vec::Vec<ConversationDefaultsGetResultAvailableEffectiveScopedModelsItem>,
    >,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum ConversationDefaultsGetResult {
    #[contract(strict)]
    #[serde(rename = "available")]
    Available {
        source: ConversationDefaultsGetResultAvailableSource,
        overrides: ConversationDefaultsGetResultAvailableOverrides,
        inherited: ConversationDefaultsGetResultAvailableInherited,
        effective: ConversationDefaultsGetResultAvailableEffective,
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsSaveParamsChangesScopedModelsItem {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConversationDefaultsSaveParamsChanges {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "defaultAgentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_agent_profile: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "scopedModels",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub scoped_models: ::std::option::Option<
        ::std::vec::Vec<ConversationDefaultsSaveParamsChangesScopedModelsItem>,
    >,
}

string_enum!(ConversationDefaultsSaveParamsResetsItem {
    OverridesDefaultAgentProfile = "/overrides/defaultAgentProfile",
    OverridesScopedModels = "/overrides/scopedModels",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "agent::creation_mutation")]
pub struct ConversationDefaultsSaveParams {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: u64,
    #[serde(rename = "expectedDigest")]
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub expected_digest: ::std::string::String,
    pub changes: ConversationDefaultsSaveParamsChanges,
    pub resets: ::std::vec::Vec<ConversationDefaultsSaveParamsResetsItem>,
    pub scope: PreferenceScope,
}

string_enum!(ConversationDefaultsSaveResultVariant0Status {
    Saved = "saved",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsSaveResultVariant0Source {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub digest: ::std::string::String,
    pub scope: PreferenceScope,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsSaveResultVariant0OverridesScopedModelsItem {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConversationDefaultsSaveResultVariant0Overrides {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "defaultAgentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_agent_profile: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "scopedModels",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub scoped_models: ::std::option::Option<
        ::std::vec::Vec<ConversationDefaultsSaveResultVariant0OverridesScopedModelsItem>,
    >,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsSaveResultVariant0 {
    pub status: ConversationDefaultsSaveResultVariant0Status,
    pub source: ConversationDefaultsSaveResultVariant0Source,
    pub overrides: ConversationDefaultsSaveResultVariant0Overrides,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ConversationDefaultsSaveResult {
    Variant0(ConversationDefaultsSaveResultVariant0),
    Variant1(ConfigurationMutationFailure),
}
impl ::std::convert::From<ConversationDefaultsSaveResultVariant0>
    for ConversationDefaultsSaveResult
{
    fn from(value: ConversationDefaultsSaveResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConfigurationMutationFailure> for ConversationDefaultsSaveResult {
    fn from(value: ConfigurationMutationFailure) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationPreviewAgentProfileParams {
    #[contract(len(min = 1))]
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub profile: ::std::string::String,
}

string_enum!(ProfileDefinitionUsableBy {
    Lead = "lead",
    Subagent = "subagent",
    Both = "both",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(ProfileDefinitionRecommendationsCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsCompaction {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auto: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<ProfileDefinitionRecommendationsCompactionProfile>,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(
        rename = "customTriggerPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub custom_trigger_percent: ::std::option::Option<u64>,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsRetry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "maxRetries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_retries: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "baseDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_delay_ms: ::std::option::Option<u64>,
}

string_enum!(ProfileDefinitionRecommendationsCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsCacheWarming {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<ProfileDefinitionRecommendationsCacheWarmingMode>,
}

string_enum!(ProfileDefinitionRecommendationsToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsToolOutputClearing {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<ProfileDefinitionRecommendationsToolOutputClearingMode>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsToolsPythonExecSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct ProfileDefinitionRecommendationsToolsPythonExec {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<ProfileDefinitionRecommendationsToolsPythonExecSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsToolsWebSearch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsToolsQuickScript {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct ProfileDefinitionRecommendationsToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "autoPromotion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub auto_promotion:
        ::std::option::Option<ProfileDefinitionRecommendationsToolsBashSettingsAutoPromotion>,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(
        rename = "maxTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_timeout_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsToolsBash {
    pub settings: ProfileDefinitionRecommendationsToolsBashSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct ProfileDefinitionRecommendationsToolsPlanPresentSettings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "approvalProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub approval_profile: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct ProfileDefinitionRecommendationsToolsPlanPresent {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<ProfileDefinitionRecommendationsToolsPlanPresentSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsToolsSubagents {
    pub enabled: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsTools {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub python_exec: ::std::option::Option<ProfileDefinitionRecommendationsToolsPythonExec>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_search: ::std::option::Option<ProfileDefinitionRecommendationsToolsWebSearch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<ProfileDefinitionRecommendationsToolsQuickScript>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_fetch: ::std::option::Option<ProfileDefinitionRecommendationsToolsWebFetch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bash: ::std::option::Option<ProfileDefinitionRecommendationsToolsBash>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub plan_present: ::std::option::Option<ProfileDefinitionRecommendationsToolsPlanPresent>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<ProfileDefinitionRecommendationsToolsSubagents>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsMcpServers {
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendationsSubagentsValueModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct ProfileDefinitionRecommendationsSubagentsValue {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ProfileDefinitionRecommendationsSubagentsValueModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ProfileDefinitionRecommendations {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ProfileDefinitionRecommendationsModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub compaction: ::std::option::Option<ProfileDefinitionRecommendationsCompaction>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<ProfileDefinitionRecommendationsRetry>,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<ProfileDefinitionRecommendationsCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing:
        ::std::option::Option<ProfileDefinitionRecommendationsToolOutputClearing>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<ProfileDefinitionRecommendationsTools>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skills: ::std::option::Option<ProfileDefinitionRecommendationsSkills>,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<ProfileDefinitionRecommendationsMcpServers>,
    #[contract(keys(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    ))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents:
        ::std::option::Option<crate::Record<ProfileDefinitionRecommendationsSubagentsValue>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(ProfileDefinitionRequirementsCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsCompaction {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auto: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<ProfileDefinitionRequirementsCompactionProfile>,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(
        rename = "customTriggerPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub custom_trigger_percent: ::std::option::Option<u64>,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsRetry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "maxRetries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_retries: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "baseDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_delay_ms: ::std::option::Option<u64>,
}

string_enum!(ProfileDefinitionRequirementsCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsCacheWarming {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<ProfileDefinitionRequirementsCacheWarmingMode>,
}

string_enum!(ProfileDefinitionRequirementsToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsToolOutputClearing {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<ProfileDefinitionRequirementsToolOutputClearingMode>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsToolsPythonExecSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct ProfileDefinitionRequirementsToolsPythonExec {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<ProfileDefinitionRequirementsToolsPythonExecSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsToolsWebSearch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsToolsQuickScript {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct ProfileDefinitionRequirementsToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "autoPromotion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub auto_promotion:
        ::std::option::Option<ProfileDefinitionRequirementsToolsBashSettingsAutoPromotion>,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(
        rename = "maxTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_timeout_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsToolsBash {
    pub settings: ProfileDefinitionRequirementsToolsBashSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct ProfileDefinitionRequirementsToolsPlanPresentSettings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "approvalProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub approval_profile: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct ProfileDefinitionRequirementsToolsPlanPresent {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<ProfileDefinitionRequirementsToolsPlanPresentSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsToolsSubagents {
    pub enabled: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsTools {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub python_exec: ::std::option::Option<ProfileDefinitionRequirementsToolsPythonExec>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_search: ::std::option::Option<ProfileDefinitionRequirementsToolsWebSearch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<ProfileDefinitionRequirementsToolsQuickScript>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_fetch: ::std::option::Option<ProfileDefinitionRequirementsToolsWebFetch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bash: ::std::option::Option<ProfileDefinitionRequirementsToolsBash>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub plan_present: ::std::option::Option<ProfileDefinitionRequirementsToolsPlanPresent>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<ProfileDefinitionRequirementsToolsSubagents>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsMcpServers {
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileDefinitionRequirementsSubagentsValueModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct ProfileDefinitionRequirementsSubagentsValue {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ProfileDefinitionRequirementsSubagentsValueModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ProfileDefinitionRequirements {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ProfileDefinitionRequirementsModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub compaction: ::std::option::Option<ProfileDefinitionRequirementsCompaction>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<ProfileDefinitionRequirementsRetry>,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<ProfileDefinitionRequirementsCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing:
        ::std::option::Option<ProfileDefinitionRequirementsToolOutputClearing>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<ProfileDefinitionRequirementsTools>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skills: ::std::option::Option<ProfileDefinitionRequirementsSkills>,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<ProfileDefinitionRequirementsMcpServers>,
    #[contract(keys(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    ))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents:
        ::std::option::Option<crate::Record<ProfileDefinitionRequirementsSubagentsValue>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ProfileDefinitionExtensions {
    #[contract(keys(regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub recommendations: ::std::option::Option<crate::Record<ExtensionEntry>>,
    #[contract(keys(regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub requirements: ::std::option::Option<crate::Record<ExtensionEntry>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "agent::profile_definition")]
pub struct ProfileDefinition {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<1>,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
    #[contract(trim, len(min = 1, max = 80))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(trim, len(min = 1, max = 200))]
    #[serde(rename = "whenToUse")]
    pub when_to_use: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(rename = "usableBy")]
    pub usable_by: ProfileDefinitionUsableBy,
    #[contract(check = "agent::instructions")]
    pub instructions: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub recommendations: ::std::option::Option<ProfileDefinitionRecommendations>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub requirements: ::std::option::Option<ProfileDefinitionRequirements>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub extensions: ::std::option::Option<ProfileDefinitionExtensions>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileTransitionPreviewChangedFieldsItem {
    pub pointer: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub before: ::serde_json::Value,
    #[serde(serialize_with = "crate::num::js")]
    pub after: ::serde_json::Value,
    #[serde(
        rename = "beforeSource",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub before_source: ::std::option::Option<FieldProvenance>,
    #[serde(
        rename = "afterSource",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub after_source: ::std::option::Option<FieldProvenance>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileTransitionPreviewUnchangedRequirementsItem {
    pub pointer: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub value: ::serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileTransitionPreview {
    #[serde(rename = "targetDefinition")]
    pub target_definition: ProfileDefinition,
    #[serde(rename = "changedFields")]
    pub changed_fields: ::std::vec::Vec<ProfileTransitionPreviewChangedFieldsItem>,
    #[serde(rename = "unchangedRequirements")]
    pub unchanged_requirements: ::std::vec::Vec<ProfileTransitionPreviewUnchangedRequirementsItem>,
    #[serde(rename = "targetProfile")]
    pub target_profile: ProfileTarget,
    pub source: Source,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: u64,
    #[serde(rename = "expectedDigest")]
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub expected_digest: ::std::string::String,
    pub recommendations: LeadSettingsOverrides,
    pub requirements: LeadSettingsOverrides,
    pub resolution: AgentResolution,
}

string_enum!(ConversationPreviewAgentProfileResultRefreshRequiredReason {
    TargetChanged = "target_changed",
    TargetUnavailable = "target_unavailable",
    TargetUntrusted = "target_untrusted",
    RequirementConflict = "requirement_conflict",
    ConfigurationChanged = "configuration_changed",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
#[contract(union)]
pub enum ConversationPreviewAgentProfileResult {
    #[contract(strict)]
    #[serde(rename = "ready")]
    Ready { preview: ProfileTransitionPreview },
    #[contract(strict)]
    #[serde(rename = "refresh_required")]
    RefreshRequired {
        reason: ConversationPreviewAgentProfileResultRefreshRequiredReason,
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        preview: ::std::option::Option<ProfileTransitionPreview>,
    },
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
}

string_enum!(ConversationSetAgentProfileParamsAction {
    Switch = "switch",
    Reapply = "reapply",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationSetAgentProfileParams {
    #[serde(rename = "targetProfile")]
    pub target_profile: ProfileTarget,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: u64,
    #[serde(rename = "expectedDigest")]
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub expected_digest: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub action: ConversationSetAgentProfileParamsAction,
}

string_enum!(ConversationSetAgentProfileResultAppliedSourceScopeScope {
    Conversation = "conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationSetAgentProfileResultAppliedSourceScope {
    pub scope: ConversationSetAgentProfileResultAppliedSourceScopeScope,
    #[contract(len(min = 1))]
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationSetAgentProfileResultAppliedSource {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub digest: ::std::string::String,
    pub scope: ConversationSetAgentProfileResultAppliedSourceScope,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub generation: u64,
}

string_enum!(ConversationSetAgentProfileResultRefreshRequiredReason {
    TargetChanged = "target_changed",
    TargetUnavailable = "target_unavailable",
    TargetUntrusted = "target_untrusted",
    RequirementConflict = "requirement_conflict",
    ConfigurationChanged = "configuration_changed",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
#[contract(union)]
pub enum ConversationSetAgentProfileResult {
    #[contract(strict)]
    #[serde(rename = "applied")]
    Applied {
        source: ConversationSetAgentProfileResultAppliedSource,
        effective: AgentConfigurationGetEffectiveResult,
    },
    #[contract(strict)]
    #[serde(rename = "refresh_required")]
    RefreshRequired {
        reason: ConversationSetAgentProfileResultRefreshRequiredReason,
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        preview: ::std::option::Option<ProfileTransitionPreview>,
    },
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
}

string_enum!(InteractionResolveResultVariant0Status {
    Resolved = "resolved",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InteractionResolveResultVariant0 {
    pub status: InteractionResolveResultVariant0Status,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum InteractionResolveResult {
    Variant0(InteractionResolveResultVariant0),
    Variant1(ConversationSetAgentProfileResult),
}
impl ::std::convert::From<InteractionResolveResultVariant0> for InteractionResolveResult {
    fn from(value: InteractionResolveResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConversationSetAgentProfileResult> for InteractionResolveResult {
    fn from(value: ConversationSetAgentProfileResult) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(AgentProfilesListParamsRole {
    Lead = "lead",
    Child = "child",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentProfilesListParams {
    pub scope: PreferenceScope,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub role: ::std::option::Option<AgentProfilesListParamsRole>,
}

string_enum!(ProfileCatalogEntryShadows {
    Builtin = "builtin",
    User = "user",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileCatalogEntry {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
    pub source: Source,
    pub path: ::std::string::String,
    #[contract(len(min = 1))]
    pub digest: ::std::string::String,
    pub definition: ::std::option::Option<ProfileDefinition>,
    #[serde(rename = "trustState")]
    pub trust_state: TrustState,
    pub applicable: bool,
    pub enabled: bool,
    pub local: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub shadows: ::std::option::Option<ProfileCatalogEntryShadows>,
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AgentProfilesListResult {
    pub profiles: ::std::vec::Vec<ProfileCatalogEntry>,
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
}

string_enum!(LegacyConfigurationFile {
    Harness = "harness",
    Capabilities = "capabilities",
    Subagents = "subagents",
    Integrations = "integrations",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "document")]
#[contract(union)]
pub enum ScopedConfigurationTarget {
    #[contract(strict, check = "agent::legacy_repair")]
    #[serde(rename = "agent")]
    Agent {
        scope: AgentScope,
        #[serde(
            rename = "legacyFile",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        legacy_file: ::std::option::Option<LegacyConfigurationFile>,
    },
    #[contract(strict)]
    #[serde(rename = "conversation-defaults")]
    ConversationDefaults { scope: PreferenceScope },
    #[contract(strict)]
    #[serde(rename = "profile")]
    Profile {
        scope: PreferenceScope,
        #[contract(
            len(min = 1, max = 32),
            regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
            message = "Name must use lowercase letters, numbers, and single hyphens"
        )]
        name: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationReloadParams {
    pub target: ScopedConfigurationTarget,
}

string_enum!(AgentConfigurationReloadResultStatus {
    Reloaded = "reloaded",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationReloadResult {
    pub status: AgentConfigurationReloadResultStatus,
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
}

string_enum!(AgentProfilesReadParamsRole {
    Lead = "lead",
    Child = "child",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentProfilesReadParams {
    pub scope: PreferenceScope,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub role: ::std::option::Option<AgentProfilesReadParamsRole>,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
}

string_enum!(AgentProfilesReadResultVariant0Status {
    Available = "available",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentProfilesReadResultVariant0 {
    pub status: AgentProfilesReadResultVariant0Status,
    pub profile: ProfileCatalogEntry,
    #[contract(len(min = 1))]
    #[serde(rename = "localDigest")]
    pub local_digest: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AgentProfilesReadResult {
    Variant0(AgentProfilesReadResultVariant0),
    Variant1(ConfigurationMutationFailure),
}
impl ::std::convert::From<AgentProfilesReadResultVariant0> for AgentProfilesReadResult {
    fn from(value: AgentProfilesReadResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConfigurationMutationFailure> for AgentProfilesReadResult {
    fn from(value: ConfigurationMutationFailure) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentProfilesSaveParams {
    pub scope: PreferenceScope,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "expectedDigest")]
    pub expected_digest: ::std::string::String,
    pub definition: ProfileDefinition,
}

string_enum!(AgentProfilesSaveResultVariant0Status {
    Saved = "saved",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentProfilesSaveResultVariant0 {
    pub status: AgentProfilesSaveResultVariant0Status,
    #[contract(len(min = 1))]
    pub digest: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AgentProfilesSaveResult {
    Variant0(AgentProfilesSaveResultVariant0),
    Variant1(ConfigurationMutationFailure),
}
impl ::std::convert::From<AgentProfilesSaveResultVariant0> for AgentProfilesSaveResult {
    fn from(value: AgentProfilesSaveResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConfigurationMutationFailure> for AgentProfilesSaveResult {
    fn from(value: ConfigurationMutationFailure) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentProfilesResetParams {
    pub scope: PreferenceScope,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "expectedDigest")]
    pub expected_digest: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationRepairPreviewParams {
    pub target: ScopedConfigurationTarget,
    #[serde(serialize_with = "crate::num::js")]
    pub replacement: ::serde_json::Value,
    #[serde(
        rename = "targetProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub target_profile: ::std::option::Option<ProfileTarget>,
}

string_enum!(AgentConfigurationRepairPreviewResultVariant0Status {
    Ready = "ready",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct RepairPreview {
    pub target: ScopedConfigurationTarget,
    #[serde(rename = "sourceDigest")]
    pub source_digest: ::std::string::String,
    #[serde(rename = "candidateDigest")]
    pub candidate_digest: ::std::string::String,
    #[contract(int)]
    #[serde(rename = "candidateVersion")]
    pub candidate_version: i64,
    #[serde(serialize_with = "crate::num::js")]
    pub candidate: ::serde_json::Value,
    #[serde(rename = "changedPaths")]
    pub changed_paths: ::std::vec::Vec<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub resolution: ::std::option::Option<AgentResolution>,
    #[serde(
        rename = "targetProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub target_profile: ::std::option::Option<ProfileTarget>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationRepairPreviewResultVariant0 {
    pub status: AgentConfigurationRepairPreviewResultVariant0Status,
    pub preview: RepairPreview,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AgentConfigurationRepairPreviewResult {
    Variant0(AgentConfigurationRepairPreviewResultVariant0),
    Variant1(ConfigurationMutationFailure),
}
impl ::std::convert::From<AgentConfigurationRepairPreviewResultVariant0>
    for AgentConfigurationRepairPreviewResult
{
    fn from(value: AgentConfigurationRepairPreviewResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConfigurationMutationFailure> for AgentConfigurationRepairPreviewResult {
    fn from(value: ConfigurationMutationFailure) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationRepairApplyParams {
    pub target: ScopedConfigurationTarget,
    #[serde(rename = "sourceDigest")]
    pub source_digest: ::std::string::String,
    #[serde(rename = "candidateDigest")]
    pub candidate_digest: ::std::string::String,
    #[contract(int)]
    #[serde(rename = "candidateVersion")]
    pub candidate_version: i64,
    #[serde(serialize_with = "crate::num::js")]
    pub candidate: ::serde_json::Value,
    #[serde(
        rename = "targetProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub target_profile: ::std::option::Option<ProfileTarget>,
}

string_enum!(AgentConfigurationRepairApplyResultVariant0Status {
    Saved = "saved",
});

string_enum!(AgentConfigurationRepairApplyResultVariant0Durability {
    Synchronized = "synchronized",
    Unsupported = "unsupported",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationRepairApplyResultVariant0 {
    pub status: AgentConfigurationRepairApplyResultVariant0Status,
    pub digest: ::std::string::String,
    #[serde(rename = "backupPath")]
    pub backup_path: ::std::option::Option<::std::string::String>,
    #[serde(rename = "receiptPath")]
    pub receipt_path: ::std::string::String,
    pub durability: AgentConfigurationRepairApplyResultVariant0Durability,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AgentConfigurationRepairApplyResult {
    Variant0(AgentConfigurationRepairApplyResultVariant0),
    Variant1(ConfigurationMutationFailure),
}
impl ::std::convert::From<AgentConfigurationRepairApplyResultVariant0>
    for AgentConfigurationRepairApplyResult
{
    fn from(value: AgentConfigurationRepairApplyResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConfigurationMutationFailure> for AgentConfigurationRepairApplyResult {
    fn from(value: ConfigurationMutationFailure) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(ConfigurationConflictStatus {
    Conflict = "conflict",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationConflict {
    pub status: ConfigurationConflictStatus,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub current: ::std::option::Option<ConfigurationVersion>,
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
}

string_enum!(ConfigurationInvalidStatus {
    Invalid = "invalid",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationInvalid {
    pub status: ConfigurationInvalidStatus,
    #[contract(items(min = 1))]
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
}

string_enum!(ConfigurationUnavailableStatus {
    Unavailable = "unavailable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationUnavailable {
    pub status: ConfigurationUnavailableStatus,
    #[contract(items(min = 1))]
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CreationPreferencesMutationChangesScopedModelsItem {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct CreationPreferencesMutationChanges {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "defaultAgentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_agent_profile: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "scopedModels",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub scoped_models:
        ::std::option::Option<::std::vec::Vec<CreationPreferencesMutationChangesScopedModelsItem>>,
}

string_enum!(CreationPreferencesMutationResetsItem {
    OverridesDefaultAgentProfile = "/overrides/defaultAgentProfile",
    OverridesScopedModels = "/overrides/scopedModels",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "agent::creation_mutation")]
pub struct CreationPreferencesMutation {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: u64,
    #[serde(rename = "expectedDigest")]
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub expected_digest: ::std::string::String,
    pub changes: CreationPreferencesMutationChanges,
    pub resets: ::std::vec::Vec<CreationPreferencesMutationResetsItem>,
}

string_enum!(EffectiveAgentViewStatus {
    Available = "available",
});

string_enum!(EffectiveAgentViewRole {
    Lead = "lead",
    Child = "child",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct EffectiveAgentView {
    pub status: EffectiveAgentViewStatus,
    #[contract(len(min = 1))]
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub role: EffectiveAgentViewRole,
    #[serde(rename = "appliedProfile")]
    pub applied_profile: ::std::option::Option<AppliedProfile>,
    pub resolution: AgentResolution,
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    pub sources: ::std::vec::Vec<ConfigurationDocumentSource>,
}

string_enum!(ProfileRefreshRequiredStatus {
    RefreshRequired = "refresh_required",
});

string_enum!(ProfileRefreshRequiredReason {
    TargetChanged = "target_changed",
    TargetUnavailable = "target_unavailable",
    TargetUntrusted = "target_untrusted",
    RequirementConflict = "requirement_conflict",
    ConfigurationChanged = "configuration_changed",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProfileRefreshRequired {
    pub status: ProfileRefreshRequiredStatus,
    pub reason: ProfileRefreshRequiredReason,
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub preview: ::std::option::Option<ProfileTransitionPreview>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentMutation {
    #[contract(int, range(min = 0, max = 9007199254740991))]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: u64,
    #[serde(rename = "expectedDigest")]
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub expected_digest: ::std::string::String,
    pub changes: LeadSettingsOverrides,
    #[contract(each(regex = r#"^\/overrides(?:\/(?:[^~/]|~[01])*)+$"#))]
    pub resets: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferencesOverridesModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(AgentPreferencesOverridesCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AgentPreferencesOverridesCompaction {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auto: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<AgentPreferencesOverridesCompactionProfile>,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(
        rename = "customTriggerPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub custom_trigger_percent: ::std::option::Option<u64>,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AgentPreferencesOverridesRetry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "maxRetries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_retries: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "baseDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_delay_ms: ::std::option::Option<u64>,
}

string_enum!(AgentPreferencesOverridesCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AgentPreferencesOverridesCacheWarming {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<AgentPreferencesOverridesCacheWarmingMode>,
}

string_enum!(AgentPreferencesOverridesToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AgentPreferencesOverridesToolOutputClearing {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<AgentPreferencesOverridesToolOutputClearingMode>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AgentPreferencesOverridesToolsPythonExecSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct AgentPreferencesOverridesToolsPythonExec {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<AgentPreferencesOverridesToolsPythonExecSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferencesOverridesToolsWebSearch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferencesOverridesToolsQuickScript {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferencesOverridesToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferencesOverridesToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AgentPreferencesOverridesToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "autoPromotion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub auto_promotion:
        ::std::option::Option<AgentPreferencesOverridesToolsBashSettingsAutoPromotion>,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(
        rename = "maxTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_timeout_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferencesOverridesToolsBash {
    pub settings: AgentPreferencesOverridesToolsBashSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AgentPreferencesOverridesToolsPlanPresentSettings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "approvalProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub approval_profile: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct AgentPreferencesOverridesToolsPlanPresent {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<AgentPreferencesOverridesToolsPlanPresentSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferencesOverridesToolsSubagents {
    pub enabled: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AgentPreferencesOverridesTools {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub python_exec: ::std::option::Option<AgentPreferencesOverridesToolsPythonExec>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_search: ::std::option::Option<AgentPreferencesOverridesToolsWebSearch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<AgentPreferencesOverridesToolsQuickScript>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_fetch: ::std::option::Option<AgentPreferencesOverridesToolsWebFetch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bash: ::std::option::Option<AgentPreferencesOverridesToolsBash>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub plan_present: ::std::option::Option<AgentPreferencesOverridesToolsPlanPresent>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<AgentPreferencesOverridesToolsSubagents>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AgentPreferencesOverridesSkillsDefaults {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<bool>,
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<bool>,
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AgentPreferencesOverridesSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<AgentPreferencesOverridesSkillsDefaults>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AgentPreferencesOverridesMcpServers {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<bool>,
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferencesOverridesSubagentsValueModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct AgentPreferencesOverridesSubagentsValue {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<AgentPreferencesOverridesSubagentsValueModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct AgentPreferencesOverrides {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<AgentPreferencesOverridesModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub compaction: ::std::option::Option<AgentPreferencesOverridesCompaction>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<AgentPreferencesOverridesRetry>,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<AgentPreferencesOverridesCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing: ::std::option::Option<AgentPreferencesOverridesToolOutputClearing>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<AgentPreferencesOverridesTools>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skills: ::std::option::Option<AgentPreferencesOverridesSkills>,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<AgentPreferencesOverridesMcpServers>,
    #[contract(keys(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    ))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<crate::Record<AgentPreferencesOverridesSubagentsValue>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreferences {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<1>,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    pub overrides: AgentPreferencesOverrides,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentSummaryModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct AgentSummary {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<AgentSummaryModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "agentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_profile: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ChildSettingsOverridesModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(ChildSettingsOverridesCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ChildSettingsOverridesCompaction {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auto: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<ChildSettingsOverridesCompactionProfile>,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(
        rename = "customTriggerPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub custom_trigger_percent: ::std::option::Option<u64>,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ChildSettingsOverridesRetry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "maxRetries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_retries: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "baseDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_delay_ms: ::std::option::Option<u64>,
}

string_enum!(ChildSettingsOverridesCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ChildSettingsOverridesCacheWarming {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<ChildSettingsOverridesCacheWarmingMode>,
}

string_enum!(ChildSettingsOverridesToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ChildSettingsOverridesToolOutputClearing {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<ChildSettingsOverridesToolOutputClearingMode>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ChildSettingsOverridesToolsPythonExecSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct ChildSettingsOverridesToolsPythonExec {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<ChildSettingsOverridesToolsPythonExecSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ChildSettingsOverridesToolsWebSearch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ChildSettingsOverridesToolsQuickScript {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ChildSettingsOverridesToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ChildSettingsOverridesToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct ChildSettingsOverridesToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "autoPromotion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub auto_promotion: ::std::option::Option<ChildSettingsOverridesToolsBashSettingsAutoPromotion>,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(
        rename = "maxTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_timeout_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ChildSettingsOverridesToolsBash {
    pub settings: ChildSettingsOverridesToolsBashSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ChildSettingsOverridesTools {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub python_exec: ::std::option::Option<ChildSettingsOverridesToolsPythonExec>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_search: ::std::option::Option<ChildSettingsOverridesToolsWebSearch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<ChildSettingsOverridesToolsQuickScript>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_fetch: ::std::option::Option<ChildSettingsOverridesToolsWebFetch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bash: ::std::option::Option<ChildSettingsOverridesToolsBash>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ChildSettingsOverridesSkillsDefaults {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<bool>,
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<bool>,
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ChildSettingsOverridesSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<ChildSettingsOverridesSkillsDefaults>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ChildSettingsOverridesMcpServers {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<bool>,
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ChildSettingsOverrides {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ChildSettingsOverridesModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub compaction: ::std::option::Option<ChildSettingsOverridesCompaction>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<ChildSettingsOverridesRetry>,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<ChildSettingsOverridesCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing: ::std::option::Option<ChildSettingsOverridesToolOutputClearing>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<ChildSettingsOverridesTools>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skills: ::std::option::Option<ChildSettingsOverridesSkills>,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<ChildSettingsOverridesMcpServers>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(CompleteChildSettingsCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsCompaction {
    pub auto: bool,
    pub profile: CompleteChildSettingsCompactionProfile,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(rename = "customTriggerPercent")]
    pub custom_trigger_percent: u64,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsRetry {
    pub enabled: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "maxRetries")]
    pub max_retries: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "baseDelayMs")]
    pub base_delay_ms: u64,
}

string_enum!(CompleteChildSettingsCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsCacheWarming {
    pub enabled: bool,
    pub mode: CompleteChildSettingsCacheWarmingMode,
}

string_enum!(CompleteChildSettingsToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsToolOutputClearing {
    pub enabled: bool,
    pub mode: CompleteChildSettingsToolOutputClearingMode,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsToolsPythonExec {
    pub enabled: bool,
    pub settings: PythonExecToolSettings,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsToolsWebSearch {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<crate::Never>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsToolsQuickScript {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<crate::Never>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(rename = "autoPromotion")]
    pub auto_promotion: CompleteChildSettingsToolsBashSettingsAutoPromotion,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(rename = "maxTimeoutMs")]
    pub max_timeout_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsToolsBash {
    pub settings: CompleteChildSettingsToolsBashSettings,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsTools {
    pub python_exec: CompleteChildSettingsToolsPythonExec,
    pub web_search: CompleteChildSettingsToolsWebSearch,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<CompleteChildSettingsToolsQuickScript>,
    pub web_fetch: CompleteChildSettingsToolsWebFetch,
    pub bash: CompleteChildSettingsToolsBash,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsSkillsDefaults {
    pub file: bool,
    pub nerve: bool,
    #[serde(rename = "agentBrowser")]
    pub agent_browser: bool,
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettingsSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    pub file: crate::Record<bool>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    pub nerve: crate::Record<bool>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(rename = "agentBrowser")]
    pub agent_browser: crate::Record<bool>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
    pub defaults: CompleteChildSettingsSkillsDefaults,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct CompleteChildSettingsMcpServers {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<bool>,
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompleteChildSettings {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<CompleteChildSettingsModel>,
    #[serde(rename = "reasoningLevel")]
    pub reasoning_level: ThinkingLevel,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(rename = "permissionRuleSetId")]
    pub permission_rule_set_id: ::std::string::String,
    pub compaction: CompleteChildSettingsCompaction,
    pub retry: CompleteChildSettingsRetry,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<CompleteChildSettingsCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing: ::std::option::Option<CompleteChildSettingsToolOutputClearing>,
    pub tools: CompleteChildSettingsTools,
    pub skills: CompleteChildSettingsSkills,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<CompleteChildSettingsMcpServers>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConversationAgentContext {
    #[contract(check = "agent::instructions")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub instructions: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "systemPrompt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub system_prompt: ::std::option::Option<::std::string::String>,
}

string_enum!(ChildConversationAgentLastTransitionKind {
    Profile = "profile",
    PlanApproval = "plan-approval",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ChildConversationAgentLastTransition {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    pub kind: ChildConversationAgentLastTransitionKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "agent::child_conversation")]
pub struct ChildConversationAgent {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<1>,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    pub overrides: ChildSettingsOverrides,
    #[serde(rename = "appliedProfile")]
    pub applied_profile: ::std::option::Option<AppliedProfile>,
    #[serde(rename = "frozenDefaults")]
    pub frozen_defaults: CompleteChildSettings,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub context: ::std::option::Option<ConversationAgentContext>,
    #[serde(
        rename = "lastTransition",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_transition: ::std::option::Option<ChildConversationAgentLastTransition>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationAgentSummariesEntriesValueModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationAgentSummariesEntriesValue {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ConversationAgentSummariesEntriesValueModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "agentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_profile: ::std::option::Option<::std::string::String>,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(rename = "observedDigest")]
    pub observed_digest: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationAgentSummaries {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<1>,
    #[contract(keys(len(min = 1)))]
    pub entries: crate::Record<ConversationAgentSummariesEntriesValue>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsOverridesScopedModelsItem {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConversationDefaultsOverrides {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "defaultAgentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_agent_profile: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "scopedModels",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub scoped_models:
        ::std::option::Option<::std::vec::Vec<ConversationDefaultsOverridesScopedModelsItem>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaults {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<1>,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    pub overrides: ConversationDefaultsOverrides,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(LeadConversationAgentOverridesCompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesCompaction {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auto: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<LeadConversationAgentOverridesCompactionProfile>,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(
        rename = "customTriggerPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub custom_trigger_percent: ::std::option::Option<u64>,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesRetry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "maxRetries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_retries: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "baseDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_delay_ms: ::std::option::Option<u64>,
}

string_enum!(LeadConversationAgentOverridesCacheWarmingMode {
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesCacheWarming {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<LeadConversationAgentOverridesCacheWarmingMode>,
}

string_enum!(LeadConversationAgentOverridesToolOutputClearingMode {
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesToolOutputClearing {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<LeadConversationAgentOverridesToolOutputClearingMode>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesToolsPythonExecSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct LeadConversationAgentOverridesToolsPythonExec {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<LeadConversationAgentOverridesToolsPythonExecSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesToolsWebSearch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesToolsQuickScript {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesToolsWebFetch {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesToolsBashSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct LeadConversationAgentOverridesToolsBashSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "autoPromotion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub auto_promotion:
        ::std::option::Option<LeadConversationAgentOverridesToolsBashSettingsAutoPromotion>,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(
        rename = "maxTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_timeout_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesToolsBash {
    pub settings: LeadConversationAgentOverridesToolsBashSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct LeadConversationAgentOverridesToolsPlanPresentSettings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "approvalProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub approval_profile: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::tool_entry")]
pub struct LeadConversationAgentOverridesToolsPlanPresent {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub settings: ::std::option::Option<LeadConversationAgentOverridesToolsPlanPresentSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesToolsSubagents {
    pub enabled: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesTools {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub python_exec: ::std::option::Option<LeadConversationAgentOverridesToolsPythonExec>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_search: ::std::option::Option<LeadConversationAgentOverridesToolsWebSearch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quick_script: ::std::option::Option<LeadConversationAgentOverridesToolsQuickScript>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub web_fetch: ::std::option::Option<LeadConversationAgentOverridesToolsWebFetch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bash: ::std::option::Option<LeadConversationAgentOverridesToolsBash>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub plan_present: ::std::option::Option<LeadConversationAgentOverridesToolsPlanPresent>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents: ::std::option::Option<LeadConversationAgentOverridesToolsSubagents>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesSkillsDefaults {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<bool>,
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<bool>,
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesSkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub file: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub nerve: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "agentBrowser",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_browser: ::std::option::Option<crate::Record<bool>>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<LeadConversationAgentOverridesSkillsDefaults>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesMcpServers {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<bool>,
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub servers: ::std::option::Option<crate::Record<bool>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentOverridesSubagentsValueModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "agent::nonempty")]
pub struct LeadConversationAgentOverridesSubagentsValue {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<LeadConversationAgentOverridesSubagentsValueModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct LeadConversationAgentOverrides {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<LeadConversationAgentOverridesModel>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub compaction: ::std::option::Option<LeadConversationAgentOverridesCompaction>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<LeadConversationAgentOverridesRetry>,
    #[serde(
        rename = "cacheWarming",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub cache_warming: ::std::option::Option<LeadConversationAgentOverridesCacheWarming>,
    #[serde(
        rename = "toolOutputClearing",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_output_clearing:
        ::std::option::Option<LeadConversationAgentOverridesToolOutputClearing>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<LeadConversationAgentOverridesTools>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skills: ::std::option::Option<LeadConversationAgentOverridesSkills>,
    #[serde(
        rename = "mcpServers",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mcp_servers: ::std::option::Option<LeadConversationAgentOverridesMcpServers>,
    #[contract(keys(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    ))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub subagents:
        ::std::option::Option<crate::Record<LeadConversationAgentOverridesSubagentsValue>>,
}

string_enum!(LeadConversationAgentLastTransitionKind {
    Profile = "profile",
    PlanApproval = "plan-approval",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgentLastTransition {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    pub kind: LeadConversationAgentLastTransitionKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LeadConversationAgent {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<1>,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    pub overrides: LeadConversationAgentOverrides,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub context: ::std::option::Option<ConversationAgentContext>,
    #[serde(rename = "appliedProfile")]
    pub applied_profile: ::std::option::Option<AppliedProfile>,
    #[serde(
        rename = "lastTransition",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_transition: ::std::option::Option<LeadConversationAgentLastTransition>,
}

pub type AgentProfilesResetResult = AgentProfilesSaveResult;

pub type AgentProfilesDeleteParams = AgentProfilesResetParams;

pub type AgentProfilesDeleteResult = AgentProfilesSaveResult;
