#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct Project {
    pub id: ::std::string::String,
    pub name: ::std::string::String,
    pub directory: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

string_enum!(ConversationStatus {
    Idle = "idle",
    Running = "running",
    Waiting = "waiting",
    Failed = "failed",
    Interrupted = "interrupted",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct Conversation {
    pub id: ::std::string::String,
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "parentConversationId")]
    pub parent_conversation_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "parentToolCallId")]
    pub parent_tool_call_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "headEventId")]
    pub head_event_id: ::std::option::Option<::std::string::String>,
    pub title: ::std::string::String,
    pub status: ConversationStatus,
    #[contract(int, range(min = 0))]
    #[serde(rename = "statusEventSequence")]
    pub status_event_sequence: u64,
    #[contract(datetime)]
    #[serde(rename = "statusClearedAt")]
    pub status_cleared_at: ::std::option::Option<::std::string::String>,
    pub paused: bool,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "nextInputSequence")]
    pub next_input_sequence: u64,
    #[contract(datetime)]
    #[serde(rename = "pinnedAt")]
    pub pinned_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "completedAt")]
    pub completed_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "lastUserMessageAt")]
    pub last_user_message_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

string_enum!(ConversationReferenceRelationship {
    Referenced = "referenced",
    Created = "created",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationReference {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "resourceKey")]
    pub resource_key: ::std::string::String,
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    pub relationship: ConversationReferenceRelationship,
    #[contract(url, check = "core::https_url")]
    pub url: ::std::option::Option<::std::string::String>,
    pub container: ::std::string::String,
    pub identifier: ::std::string::String,
}

string_enum!(ConversationSummaryPendingInputKind {
    Approval = "approval",
    UserInput = "user_input",
    PlanReview = "plan_review",
    ConfigurationBlocked = "configuration_blocked",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationSummaryPendingInput {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "conversationTitle")]
    pub conversation_title: ::std::string::String,
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::string::String,
    pub kind: ConversationSummaryPendingInputKind,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationSummary {
    pub id: ::std::string::String,
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "parentConversationId")]
    pub parent_conversation_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "parentToolCallId")]
    pub parent_tool_call_id: ::std::option::Option<::std::string::String>,
    pub title: ::std::string::String,
    pub status: ConversationStatus,
    #[contract(datetime)]
    #[serde(rename = "statusClearedAt")]
    pub status_cleared_at: ::std::option::Option<::std::string::String>,
    pub paused: bool,
    #[contract(datetime)]
    #[serde(rename = "pinnedAt")]
    pub pinned_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "completedAt")]
    pub completed_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "lastUserMessageAt")]
    pub last_user_message_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(
        rename = "lastParentPromptAt",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_parent_prompt_at: ::std::option::Option<::std::option::Option<::std::string::String>>,
    pub references: ::std::vec::Vec<ConversationReference>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "childCount")]
    pub child_count: u64,
    #[serde(rename = "pendingWork")]
    pub pending_work: bool,
    #[serde(rename = "pendingInput")]
    pub pending_input: ::std::option::Option<ConversationSummaryPendingInput>,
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
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ModelSelection>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(
        rename = "permissionRuleSetId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationHistoryConfig {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ModelSelection>,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
    #[serde(
        rename = "systemPrompt",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub system_prompt: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[contract(check = "agent::instructions")]
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub instructions: ::std::option::Option<::std::option::Option<::std::string::String>>,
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
    #[serde(rename = "workingDirectory")]
    pub working_directory: ::std::string::String,
}

string_enum!(ToolCallOrigin {
    Model = "model",
    User = "user",
});

string_enum!(ToolCallState {
    Supervising = "supervising",
    AwaitingApproval = "awaiting_approval",
    Ready = "ready",
    Running = "running",
    AwaitingInput = "awaiting_input",
});

string_enum!(SupervisionDecision {
    Allow = "allow",
    Approval = "approval",
    Deny = "deny",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ToolApprovalBinding {
    #[contract(len(min = 1))]
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "toolName")]
    pub tool_name: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(rename = "argumentsDigest")]
    pub arguments_digest: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(rename = "executionTargetDigest")]
    pub execution_target_digest: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(rename = "policyAuthorityDigest")]
    pub policy_authority_digest: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct Supervision {
    pub decision: SupervisionDecision,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub approval: ::std::option::Option<ToolApprovalBinding>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
    #[contract(preprocess = "core::legacy_risk")]
    #[serde(
        rename = "effectiveRisk",
        deserialize_with = "crate::checks::core::stored_risk",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub effective_risk: ::std::option::Option<ToolRisk>,
    #[serde(
        rename = "matchedRule",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub matched_rule: ::std::option::Option<::serde_json::Value>,
    #[serde(rename = "suggestedRules")]
    #[serde(serialize_with = "crate::num::js")]
    pub suggested_rules: ::std::vec::Vec<::serde_json::Value>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub operations: ::std::option::Option<::std::vec::Vec<QuickScriptOperation>>,
    #[contract(json)]
    #[serde(serialize_with = "crate::num::js")]
    pub authority: ::serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApprovalRequest {
    pub reason: ::std::string::String,
    #[serde(rename = "suggestedRules")]
    #[serde(serialize_with = "crate::num::js")]
    pub suggested_rules: ::std::vec::Vec<::serde_json::Value>,
}

string_enum!(ApprovalResolutionKind {
    Approval = "approval",
});

string_enum!(ApprovalResolutionDecision {
    Approve = "approve",
    Deny = "deny",
});

string_enum!(ApprovalResolutionPersistScope {
    Conversation = "conversation",
    Project = "project",
    User = "user",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApprovalResolution {
    pub kind: ApprovalResolutionKind,
    pub decision: ApprovalResolutionDecision,
    #[serde(
        rename = "persistScope",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub persist_scope: ::std::option::Option<ApprovalResolutionPersistScope>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UserInputOption {
    #[contract(len(min = 1, max = 200))]
    pub label: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub recommended: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UserInputQuestion {
    #[contract(len(min = 1, max = 40), regex = "^[a-z0-9_-]+$")]
    pub id: ::std::string::String,
    pub question: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub context: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub recommendation: ::std::option::Option<::std::string::String>,
    #[contract(items(max = 10), check = "core::user_input_options")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub options: ::std::option::Option<::std::vec::Vec<UserInputOption>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct UserInputRequest {
    #[contract(items(min = 1, max = 20), check = "core::user_input_questions")]
    pub questions: ::std::vec::Vec<UserInputQuestion>,
}

string_enum!(UserInputResolutionKind {
    UserInput = "user_input",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct UserInputAnswer {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub option: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub text: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum UserInputResolutionAnswersValue {
    Variant0(::std::string::String),
    Variant1(::std::vec::Vec<::std::string::String>),
    Variant2(UserInputAnswer),
}
impl ::std::convert::From<::std::string::String> for UserInputResolutionAnswersValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<::std::string::String>>
    for UserInputResolutionAnswersValue
{
    fn from(value: ::std::vec::Vec<::std::string::String>) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<UserInputAnswer> for UserInputResolutionAnswersValue {
    fn from(value: UserInputAnswer) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct UserInputResolution {
    pub kind: UserInputResolutionKind,
    pub answers: crate::Record<UserInputResolutionAnswersValue>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub dismissed: ::std::option::Option<crate::lit::True>,
    /// With `dismissed`: the run ends instead of continuing without answers.
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stop: ::std::option::Option<crate::lit::True>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PlanReviewRequest {
    #[serde(rename = "targetProfile")]
    pub target_profile: ProfileTarget,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: u64,
    #[serde(rename = "expectedDigest")]
    #[contract(regex = "^[a-f0-9]{64}$", or_literal = "missing")]
    pub expected_digest: ::std::string::String,
    #[serde(rename = "assetId")]
    pub asset_id: ::std::string::String,
    pub path: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub summary: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub content: ::std::option::Option<::std::string::String>,
}

string_enum!(ConversationScope {
    User = "user",
    Project = "project",
    Conversation = "conversation",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConfigurationBlockedRequest {
    #[contract(items(min = 1))]
    pub diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
}

string_enum!(ConfigurationBlockedResolutionKind {
    ConfigurationBlocked = "configuration_blocked",
});

string_enum!(ConfigurationBlockedResolutionDecision {
    Retry = "retry",
    Cancel = "cancel",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationBlockedResolution {
    pub kind: ConfigurationBlockedResolutionKind,
    pub decision: ConfigurationBlockedResolutionDecision,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum Interaction {
    #[serde(rename = "approval")]
    Approval {
        request: ApprovalRequest,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        resolution: ::std::option::Option<ApprovalResolution>,
        #[serde(
            rename = "resolutionRequestId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        resolution_request_id: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "user_input")]
    UserInput {
        #[contract(preprocess = "core::user_input_shape")]
        #[serde(deserialize_with = "crate::checks::core::stored_user_input")]
        request: UserInputRequest,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        resolution: ::std::option::Option<UserInputResolution>,
        #[serde(
            rename = "resolutionRequestId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        resolution_request_id: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "plan_review")]
    PlanReview {
        request: PlanReviewRequest,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        resolution: ::std::option::Option<PlanReviewResolution>,
        #[serde(
            rename = "resolutionRequestId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        resolution_request_id: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict)]
    #[serde(rename = "configuration_blocked")]
    ConfigurationBlocked {
        request: ConfigurationBlockedRequest,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        resolution: ::std::option::Option<ConfigurationBlockedResolution>,
        #[contract(len(min = 1))]
        #[serde(
            rename = "resolutionRequestId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        resolution_request_id: ::std::option::Option<::std::string::String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(check = "core::tool_call")]
pub struct ToolCall {
    pub id: ::std::string::String,
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "turnId")]
    pub turn_id: ::std::string::String,
    #[serde(rename = "providerCallId")]
    pub provider_call_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "assistantEventId")]
    pub assistant_event_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "contentIndex")]
    pub content_index: ::std::option::Option<u64>,
    pub origin: ToolCallOrigin,
    #[serde(rename = "toolName")]
    pub tool_name: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub arguments: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub state: ToolCallState,
    pub supervision: ::std::option::Option<Supervision>,
    pub interaction: ::std::option::Option<Interaction>,
    #[serde(rename = "executionClaim")]
    pub execution_claim: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

string_enum!(InputSource {
    User = "user",
    ParentConversation = "parent_conversation",
    System = "system",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum SystemNoticeTaskResultTask {
    #[serde(rename = "bash")]
    Bash {
        id: ::std::string::String,
        #[contract(int)]
        #[serde(rename = "exitCode")]
        exit_code: ::std::option::Option<i64>,
    },
    #[serde(rename = "subagent")]
    Subagent {
        id: ::std::string::String,
        #[serde(rename = "assignmentId")]
        assignment_id: ::std::string::String,
    },
    #[serde(rename = "launch")]
    Launch {
        id: ::std::string::String,
        name: ::std::string::String,
        command: ::std::string::String,
        #[contract(int)]
        #[serde(rename = "exitCode")]
        exit_code: ::std::option::Option<i64>,
    },
}

string_enum!(TaskOutcome {
    Completed = "completed",
    Failed = "failed",
    Cancelled = "cancelled",
    TimedOut = "timed_out",
    Interrupted = "interrupted",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "subtype")]
pub enum SystemNotice {
    #[serde(rename = "task_result")]
    TaskResult {
        producer: ::std::string::String,
        task: SystemNoticeTaskResultTask,
        outcome: TaskOutcome,
        text: ::std::string::String,
        #[serde(rename = "assetIds")]
        asset_ids: ::std::vec::Vec<::std::string::String>,
    },
    #[serde(rename = "user_intervention")]
    UserIntervention {
        producer: ::std::string::String,
        text: ::std::string::String,
    },
    #[serde(rename = "notification")]
    Notification {
        producer: ::std::string::String,
        text: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum QueuedInputContent {
    Variant0(::std::string::String),
    Variant1(SystemNotice),
}
impl ::std::convert::From<::std::string::String> for QueuedInputContent {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<SystemNotice> for QueuedInputContent {
    fn from(value: SystemNotice) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(DeliveryTarget {
    NextTurn = "next_turn",
    SpecificExecution = "specific_execution",
    NextExecution = "next_execution",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "core::queued_input")]
pub struct QueuedInput {
    #[serde(rename = "inputId")]
    pub input_id: ::std::string::String,
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "acceptanceSequence")]
    pub acceptance_sequence: u64,
    pub source: InputSource,
    #[serde(rename = "senderConversationId")]
    pub sender_conversation_id: ::std::option::Option<::std::string::String>,
    pub content: QueuedInputContent,
    #[serde(rename = "deliveryTarget")]
    pub delivery_target: DeliveryTarget,
    #[serde(rename = "targetExecutionId")]
    pub target_execution_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "wakeWhenIdle")]
    pub wake_when_idle: bool,
    #[contract(datetime)]
    #[serde(rename = "acceptedAt")]
    pub accepted_at: ::std::string::String,
}

string_enum!(AsyncBashStatus {
    Running = "running",
    Completed = "completed",
    Failed = "failed",
    TimedOut = "timed_out",
    Cancelled = "cancelled",
    Lost = "lost",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AsyncBash {
    pub id: ::std::string::String,
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::string::String,
    pub command: ::std::string::String,
    #[serde(rename = "workingDirectory")]
    pub working_directory: ::std::string::String,
    pub status: AsyncBashStatus,
    #[serde(rename = "processRef")]
    pub process_ref: ::std::option::Option<::std::string::String>,
    #[contract(int)]
    #[serde(rename = "exitCode")]
    pub exit_code: ::std::option::Option<i64>,
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "finishedAt")]
    pub finished_at: ::std::option::Option<::std::string::String>,
}

string_enum!(CompactionOperationReason {
    Manual = "manual",
    Threshold = "threshold",
    Overflow = "overflow",
});

string_enum!(CompactionOperationStatus {
    Queued = "queued",
    Running = "running",
    Stopping = "stopping",
    Completed = "completed",
    Failed = "failed",
    Cancelled = "cancelled",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum CompactionOperationAttempt {
    Variant0(crate::lit::Int<1>),
    Variant1(crate::lit::Int<2>),
}
impl ::std::convert::From<crate::lit::Int<1>> for CompactionOperationAttempt {
    fn from(value: crate::lit::Int<1>) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<crate::lit::Int<2>> for CompactionOperationAttempt {
    fn from(value: crate::lit::Int<2>) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CompactionOperation {
    pub id: ::std::string::String,
    #[contract(int, range(gt = 0))]
    pub revision: u64,
    pub reason: CompactionOperationReason,
    pub status: CompactionOperationStatus,
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(
        rename = "endedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ended_at: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "executionId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub execution_id: ::std::option::Option<::std::string::String>,
    /// Only while queued: inputs with a lower `acceptanceSequence` go first.
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "inputSequence",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub input_sequence: ::std::option::Option<u64>,
    #[serde(rename = "headEventId")]
    pub head_event_id: ::std::option::Option<::std::string::String>,
    pub attempt: CompactionOperationAttempt,
    #[contract(len(max = 65536))]
    #[serde(rename = "summaryPreview")]
    pub summary_preview: ::std::string::String,
    #[serde(
        rename = "eventId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub event_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "errorMessage",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub error_message: ::std::option::Option<::std::string::String>,
    /// Failed only because everything since the last checkpoint is recent enough to keep.
    #[serde(
        rename = "nothingToCompact",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub nothing_to_compact: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationSnapshot {
    pub conversation: Conversation,
    #[contract(int, range(min = 0))]
    #[serde(rename = "lastSequence")]
    pub last_sequence: u64,
    pub config: ConversationHistoryConfig,
    #[serde(rename = "toolCalls")]
    pub tool_calls: ::std::vec::Vec<ToolCall>,
    pub queue: ::std::vec::Vec<QueuedInput>,
    #[serde(rename = "asyncBash")]
    pub async_bash: ::std::vec::Vec<AsyncBash>,
    pub children: ::std::vec::Vec<ConversationSummary>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub compaction: ::std::option::Option<::std::option::Option<CompactionOperation>>,
}

string_enum!(ConversationEventUserMessageLlmRepresentation {
    User = "user",
});

string_enum!(UserMessagePayloadSource {
    User = "user",
    ParentConversation = "parent_conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UserMessagePayload {
    pub text: ::std::string::String,
    #[serde(rename = "originalText")]
    pub original_text: ::std::string::String,
    #[contract(datetime)]
    #[serde(
        rename = "acceptedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub accepted_at: ::std::option::Option<::std::string::String>,
    pub source: UserMessagePayloadSource,
    #[serde(rename = "senderConversationId")]
    pub sender_conversation_id: ::std::option::Option<::std::string::String>,
}

string_enum!(ConversationEventAssistantMessageLlmRepresentation {
    Assistant = "assistant",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum ConversationEventAssistantMessagePayloadContentItem {
    #[serde(rename = "text")]
    Text { text: ::std::string::String },
    #[serde(rename = "thinking")]
    Thinking {
        thinking: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        redacted: ::std::option::Option<bool>,
    },
    #[serde(rename = "toolCall")]
    ToolCall {
        id: ::std::string::String,
        name: ::std::string::String,
        #[serde(serialize_with = "crate::num::js")]
        arguments: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
        #[serde(
            rename = "argumentsError",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        arguments_error: ::std::option::Option<::std::string::String>,
        #[serde(
            rename = "thoughtSignature",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        thought_signature: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        namespace: ::std::option::Option<::std::string::String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct UsageCost {
    #[serde(serialize_with = "crate::num::f64")]
    pub input: f64,
    #[serde(serialize_with = "crate::num::f64")]
    pub output: f64,
    #[serde(rename = "cacheRead", serialize_with = "crate::num::f64")]
    pub cache_read: f64,
    #[serde(rename = "cacheWrite", serialize_with = "crate::num::f64")]
    pub cache_write: f64,
    #[serde(serialize_with = "crate::num::f64")]
    pub total: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct Usage {
    #[serde(serialize_with = "crate::num::f64")]
    pub input: f64,
    #[serde(serialize_with = "crate::num::f64")]
    pub output: f64,
    #[serde(rename = "cacheRead", serialize_with = "crate::num::f64")]
    pub cache_read: f64,
    #[serde(rename = "cacheWrite", serialize_with = "crate::num::f64")]
    pub cache_write: f64,
    #[serde(
        rename = "cacheWrite1h",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub cache_write1h: ::std::option::Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub reasoning: ::std::option::Option<f64>,
    #[serde(rename = "totalTokens", serialize_with = "crate::num::f64")]
    pub total_tokens: f64,
    pub cost: UsageCost,
}

string_enum!(ConversationEventAssistantMessagePayloadStopReason {
    Pending = "pending",
    Stop = "stop",
    Length = "length",
    ToolUse = "toolUse",
    Error = "error",
    Aborted = "aborted",
    Deferred = "deferred",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationEventAssistantMessagePayload {
    pub content: ::std::vec::Vec<ConversationEventAssistantMessagePayloadContentItem>,
    pub usage: Usage,
    #[serde(rename = "stopReason")]
    pub stop_reason: ConversationEventAssistantMessagePayloadStopReason,
    pub api: ::std::string::String,
    pub provider: ::std::string::String,
    pub model: ::std::string::String,
    #[serde(
        rename = "errorMessage",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub error_message: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "responseModel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub response_model: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "responseId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub response_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "providerThinkingLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub provider_thinking_level: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "rawStopReason",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub raw_stop_reason: ::std::option::Option<::std::string::String>,
}

string_enum!(ConversationEventSystemEventLlmRepresentation {
    None = "none",
    User = "user",
});

string_enum!(SystemEventPayloadVariant0Subtype {
    TaskResult = "task_result",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum SystemEventPayloadVariant0Task {
    #[serde(rename = "bash")]
    Bash {
        id: ::std::string::String,
        #[contract(int)]
        #[serde(rename = "exitCode")]
        exit_code: ::std::option::Option<i64>,
    },
    #[serde(rename = "subagent")]
    Subagent {
        id: ::std::string::String,
        #[serde(rename = "assignmentId")]
        assignment_id: ::std::string::String,
    },
    #[serde(rename = "launch")]
    Launch {
        id: ::std::string::String,
        name: ::std::string::String,
        command: ::std::string::String,
        #[contract(int)]
        #[serde(rename = "exitCode")]
        exit_code: ::std::option::Option<i64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SystemEventPayloadVariant0 {
    pub subtype: SystemEventPayloadVariant0Subtype,
    pub producer: ::std::string::String,
    pub task: SystemEventPayloadVariant0Task,
    pub outcome: TaskOutcome,
    pub text: ::std::string::String,
    #[serde(rename = "assetIds")]
    pub asset_ids: ::std::vec::Vec<::std::string::String>,
}

string_enum!(SystemEventPayloadVariant1Subtype {
    UserIntervention = "user_intervention",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SystemEventPayloadVariant1 {
    pub subtype: SystemEventPayloadVariant1Subtype,
    pub producer: ::std::string::String,
    pub text: ::std::string::String,
}

string_enum!(SystemEventPayloadVariant2Subtype {
    Notification = "notification",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SystemEventPayloadVariant2 {
    pub subtype: SystemEventPayloadVariant2Subtype,
    pub producer: ::std::string::String,
    pub text: ::std::string::String,
}

string_enum!(ExecutionStatePayloadVariant0Subtype {
    ExecutionState = "execution_state",
});

string_enum!(ExecutionStatePayloadVariant0Transition {
    Started = "started",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ExecutionStatePayloadVariant0Retry {
    #[contract(int, range(gt = 0))]
    pub attempt: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "maxAttempts")]
    pub max_attempts: u64,
    #[contract(range(min = 0))]
    #[serde(rename = "delayMs", serialize_with = "crate::num::f64")]
    pub delay_ms: f64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub exhausted: ::std::option::Option<bool>,
    pub error: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ExecutionStatePayloadVariant0Waiting {
    #[serde(
        rename = "toolCallId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_call_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "childConversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub child_conversation_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ExecutionStatePayloadVariant0Failure {
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub category: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ExecutionStatePayloadVariant0 {
    pub subtype: ExecutionStatePayloadVariant0Subtype,
    pub transition: ExecutionStatePayloadVariant0Transition,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<ExecutionStatePayloadVariant0Retry>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub waiting: ::std::option::Option<ExecutionStatePayloadVariant0Waiting>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub failure: ::std::option::Option<ExecutionStatePayloadVariant0Failure>,
}

string_enum!(ExecutionStatePayloadVariant1Subtype {
    ExecutionState = "execution_state",
});

string_enum!(ExecutionStatePayloadVariant1Transition {
    Waiting = "waiting",
    Retrying = "retrying",
    Completed = "completed",
    Failed = "failed",
    Cancelled = "cancelled",
    Interrupted = "interrupted",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ExecutionStatePayloadVariant1Retry {
    #[contract(int, range(gt = 0))]
    pub attempt: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "maxAttempts")]
    pub max_attempts: u64,
    #[contract(range(min = 0))]
    #[serde(rename = "delayMs", serialize_with = "crate::num::f64")]
    pub delay_ms: f64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub exhausted: ::std::option::Option<bool>,
    pub error: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ExecutionStatePayloadVariant1Waiting {
    #[serde(
        rename = "toolCallId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_call_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "childConversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub child_conversation_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ExecutionStatePayloadVariant1Failure {
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub category: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ExecutionStatePayloadVariant1 {
    pub subtype: ExecutionStatePayloadVariant1Subtype,
    pub transition: ExecutionStatePayloadVariant1Transition,
    #[serde(rename = "executionId")]
    pub execution_id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<ExecutionStatePayloadVariant1Retry>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub waiting: ::std::option::Option<ExecutionStatePayloadVariant1Waiting>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub failure: ::std::option::Option<ExecutionStatePayloadVariant1Failure>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "transition")]
pub enum ExecutionStatePayload {
    Variant0(ExecutionStatePayloadVariant0),
    Variant1(ExecutionStatePayloadVariant1),
}
impl ::std::convert::From<ExecutionStatePayloadVariant0> for ExecutionStatePayload {
    fn from(value: ExecutionStatePayloadVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ExecutionStatePayloadVariant1> for ExecutionStatePayload {
    fn from(value: ExecutionStatePayloadVariant1) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(ForkNoticePayloadSubtype {
    Fork = "fork",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ForkNoticePayload {
    pub subtype: ForkNoticePayloadSubtype,
    #[serde(rename = "sourceConversationId")]
    pub source_conversation_id: ::std::string::String,
    #[serde(rename = "sourceTitle")]
    pub source_title: ::std::string::String,
    pub subagents: ::std::vec::Vec<::std::string::String>,
    pub text: ::std::string::String,
}

string_enum!(CacheWarmPayloadSubtype {
    CacheWarm = "cache_warm",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct CacheWarmPayload {
    pub subtype: CacheWarmPayloadSubtype,
    pub usage: Usage,
    pub api: ::std::string::String,
    pub provider: ::std::string::String,
    pub model: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "subtype")]
pub enum SystemEventPayload {
    Variant0(SystemEventPayloadVariant0),
    Variant1(SystemEventPayloadVariant1),
    Variant2(SystemEventPayloadVariant2),
    Variant3(ExecutionStatePayload),
    Variant4(ForkNoticePayload),
    Variant5(CacheWarmPayload),
}
impl ::std::convert::From<SystemEventPayloadVariant0> for SystemEventPayload {
    fn from(value: SystemEventPayloadVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<SystemEventPayloadVariant1> for SystemEventPayload {
    fn from(value: SystemEventPayloadVariant1) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<SystemEventPayloadVariant2> for SystemEventPayload {
    fn from(value: SystemEventPayloadVariant2) -> Self {
        Self::Variant2(value)
    }
}
impl ::std::convert::From<ExecutionStatePayload> for SystemEventPayload {
    fn from(value: ExecutionStatePayload) -> Self {
        Self::Variant3(value)
    }
}
impl ::std::convert::From<ForkNoticePayload> for SystemEventPayload {
    fn from(value: ForkNoticePayload) -> Self {
        Self::Variant4(value)
    }
}
impl ::std::convert::From<CacheWarmPayload> for SystemEventPayload {
    fn from(value: CacheWarmPayload) -> Self {
        Self::Variant5(value)
    }
}

string_enum!(ConversationEventCompactionLlmRepresentation {
    User = "user",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct CompactionPayload {
    pub summary: ::std::string::String,
    #[serde(rename = "firstKeptEventId")]
    pub first_kept_event_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "tokensBefore")]
    pub tokens_before: u64,
    #[serde(serialize_with = "crate::num::js")]
    #[contract(json)]
    pub details: ::std::option::Option<::serde_json::Value>,
}

string_enum!(LlmRepresentation {
    None = "none",
    User = "user",
    Assistant = "assistant",
    ToolResult = "tool_result",
});

string_enum!(ToolCallOutcome {
    Completed = "completed",
    Failed = "failed",
    Denied = "denied",
    Cancelled = "cancelled",
    Indeterminate = "indeterminate",
});

string_enum!(ToolUserProjectionPreviewOverflowDirection {
    Head = "head",
    Tail = "tail",
    Mixed = "mixed",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ToolUserProjectionPreviewOverflow {
    #[contract(range(min = 0))]
    #[serde(serialize_with = "crate::num::f64")]
    pub hidden: f64,
    pub noun: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub direction: ::std::option::Option<ToolUserProjectionPreviewOverflowDirection>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ToolUserProjection {
    #[serde(rename = "argsPreview")]
    #[serde(serialize_with = "crate::num::js")]
    #[contract(json)]
    pub args_preview: ::serde_json::Value,
    #[serde(rename = "resultPreview")]
    #[serde(serialize_with = "crate::num::js")]
    #[contract(json)]
    pub result_preview: ::serde_json::Value,
    #[serde(
        rename = "previewOverflow",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub preview_overflow: ::std::option::Option<ToolUserProjectionPreviewOverflow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "kind")]
pub enum InteractionResolution {
    Variant0(ApprovalResolution),
    Variant1(UserInputResolution),
    Variant2(PlanReviewResolution),
    Variant3(ConfigurationBlockedResolution),
}
impl ::std::convert::From<ApprovalResolution> for InteractionResolution {
    fn from(value: ApprovalResolution) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<UserInputResolution> for InteractionResolution {
    fn from(value: UserInputResolution) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<PlanReviewResolution> for InteractionResolution {
    fn from(value: PlanReviewResolution) -> Self {
        Self::Variant2(value)
    }
}
impl ::std::convert::From<ConfigurationBlockedResolution> for InteractionResolution {
    fn from(value: ConfigurationBlockedResolution) -> Self {
        Self::Variant3(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationEventToolCallResponsePayload {
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::string::String,
    #[serde(rename = "providerCallId")]
    pub provider_call_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "toolName")]
    pub tool_name: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub arguments: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub origin: ToolCallOrigin,
    #[serde(rename = "assistantEventId")]
    pub assistant_event_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "contentIndex")]
    pub content_index: ::std::option::Option<u64>,
    pub outcome: ToolCallOutcome,
    #[contract(datetime)]
    #[serde(
        rename = "startedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub started_at: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "agentProjectionSnapshot",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_projection_snapshot: ::std::option::Option<AgentProjectionSnapshot>,
    #[serde(rename = "userProjection")]
    pub user_projection: ToolUserProjection,
    pub supervision: ::std::option::Option<Supervision>,
    #[serde(rename = "interactionResolution")]
    pub interaction_resolution: ::std::option::Option<InteractionResolution>,
    #[serde(rename = "resolutionRequestId")]
    pub resolution_request_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "assetIds")]
    pub asset_ids: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum ConversationEvent {
    #[contract(tag_at = 7)]
    #[serde(rename = "user_message")]
    UserMessage {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: ConversationEventUserMessageLlmRepresentation,
        payload: UserMessagePayload,
    },
    #[contract(tag_at = 7)]
    #[serde(rename = "assistant_message")]
    AssistantMessage {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: ConversationEventAssistantMessageLlmRepresentation,
        payload: ConversationEventAssistantMessagePayload,
    },
    #[contract(tag_at = 7)]
    #[serde(rename = "system_event")]
    SystemEvent {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: ConversationEventSystemEventLlmRepresentation,
        payload: SystemEventPayload,
    },
    #[contract(tag_at = 7)]
    #[serde(rename = "compaction")]
    Compaction {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: ConversationEventCompactionLlmRepresentation,
        payload: CompactionPayload,
    },
    #[contract(tag_at = 7)]
    #[serde(rename = "tool_call_response")]
    ToolCallResponse {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: LlmRepresentation,
        payload: ConversationEventToolCallResponsePayload,
    },
}

string_enum!(ConversationEventType {
    UserMessage = "user_message",
    AssistantMessage = "assistant_message",
    SystemEvent = "system_event",
    ToolCallResponse = "tool_call_response",
    Compaction = "compaction",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct EventTreeNode {
    pub id: ::std::string::String,
    #[serde(rename = "previousEventId")]
    pub previous_event_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "type")]
    pub type_: ConversationEventType,
    pub text: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(rename = "toolCalls")]
    pub tool_calls: u64,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ToolProgress {
    pub chunk: ::std::string::String,
    #[contract(regex = "^[a-z][a-z0-9_-]{0,31}$")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stream: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum LiveDelta {
    #[serde(rename = "assistant_reset")]
    AssistantReset {
        #[serde(rename = "turnId")]
        turn_id: ::std::string::String,
    },
    #[serde(rename = "assistant_text")]
    AssistantText {
        #[serde(rename = "turnId")]
        turn_id: ::std::string::String,
        #[contract(int, range(min = 0))]
        #[serde(rename = "contentIndex")]
        content_index: u64,
        delta: ::std::string::String,
    },
    #[serde(rename = "assistant_thinking")]
    AssistantThinking {
        #[serde(rename = "turnId")]
        turn_id: ::std::string::String,
        #[contract(int, range(min = 0))]
        #[serde(rename = "contentIndex")]
        content_index: u64,
        delta: ::std::string::String,
    },
    #[serde(rename = "tool_call_arguments")]
    ToolCallArguments {
        #[serde(rename = "turnId")]
        turn_id: ::std::string::String,
        #[contract(int, range(min = 0))]
        #[serde(rename = "contentIndex")]
        content_index: u64,
        #[serde(rename = "providerCallId")]
        provider_call_id: ::std::string::String,
        name: ::std::string::String,
        #[serde(rename = "partialArgsText")]
        partial_args_text: ::std::string::String,
    },
    #[serde(rename = "tool_progress")]
    ToolProgress {
        #[serde(rename = "toolCallId")]
        tool_call_id: ::std::string::String,
        update: ToolProgress,
    },
    #[serde(rename = "execution_activity")]
    ExecutionActivity { activity: ::std::string::String },
}

string_enum!(TrustState {
    NeedsReview = "needs_review",
    Trusted = "trusted",
    Declined = "declined",
});

string_enum!(Source {
    Builtin = "builtin",
    User = "user",
    Project = "project",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum StoredToolResultContentBlocksItem {
    #[serde(rename = "text")]
    Text {
        text: ::std::string::String,
        #[serde(
            rename = "textSignature",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        text_signature: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "image")]
    Image {
        #[serde(rename = "assetId")]
        asset_id: ::std::string::String,
        #[serde(rename = "mimeType")]
        mime_type: ::std::string::String,
        #[contract(range(min = 0))]
        #[serde(
            rename = "byteLength",
            default,
            skip_serializing_if = "::std::option::Option::is_none",
            serialize_with = "crate::num::opt"
        )]
        byte_length: ::std::option::Option<f64>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct StoredToolResult {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub content: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "contentBlocks",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub content_blocks: ::std::option::Option<::std::vec::Vec<StoredToolResultContentBlocksItem>>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    #[contract(json)]
    pub details: ::std::option::Option<::serde_json::Value>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub entries: ::std::option::Option<::std::vec::Vec<FileEntry>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matches: ::std::option::Option<::std::vec::Vec<GrepMatch>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stdout: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stderr: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "exitCode",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub exit_code: ::std::option::Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationListParams {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(
        rename = "parentConversationId",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub parent_conversation_id: ::std::option::Option<::std::option::Option<::std::string::String>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConversationCreateParamsConfig {
    #[serde(
        rename = "systemPrompt",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub system_prompt: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[contract(check = "agent::instructions")]
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub instructions: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[serde(
        rename = "workingDirectory",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub working_directory: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationCreateParams {
    pub id: ::std::string::String,
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(
        rename = "parentConversationId",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub parent_conversation_id: ::std::option::Option<::std::option::Option<::std::string::String>>,
    pub title: ::std::string::String,
    pub config: ConversationCreateParamsConfig,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub overrides: ::std::option::Option<LeadSettingsOverrides>,
    #[serde(
        rename = "agentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_profile: ::std::option::Option<ProfileTarget>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ConversationUpdateParamsPatch {
    #[contract(trim, len(min = 1, max = 200))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pinned: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub completed: ::std::option::Option<bool>,
    #[serde(
        rename = "clearStatus",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub clear_status: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationUpdateParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub patch: ConversationUpdateParamsPatch,
}

string_enum!(InputSubmitParamsSource {
    User = "user",
    ParentConversation = "parent_conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "core::submit_input")]
pub struct InputSubmitParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "inputId")]
    pub input_id: ::std::string::String,
    pub text: ::std::string::String,
    #[serde(
        rename = "deliveryTarget",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub delivery_target: ::std::option::Option<DeliveryTarget>,
    #[serde(
        rename = "targetExecutionId",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub target_execution_id: ::std::option::Option<::std::option::Option<::std::string::String>>,
    pub source: InputSubmitParamsSource,
    #[serde(
        rename = "senderConversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub sender_conversation_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "wakeWhenIdle",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub wake_when_idle: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationUsageSummary {
    #[contract(int, range(min = 0))]
    #[serde(rename = "responseCount")]
    pub response_count: u64,
    #[serde(serialize_with = "crate::num::f64")]
    pub input: f64,
    #[serde(serialize_with = "crate::num::f64")]
    pub output: f64,
    #[serde(rename = "cacheRead", serialize_with = "crate::num::f64")]
    pub cache_read: f64,
    #[serde(rename = "cacheWrite", serialize_with = "crate::num::f64")]
    pub cache_write: f64,
    #[serde(rename = "totalTokens", serialize_with = "crate::num::f64")]
    pub total_tokens: f64,
    #[serde(serialize_with = "crate::num::f64")]
    pub cost: f64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "cacheWarmCount")]
    pub cache_warm_count: u64,
    #[serde(rename = "cacheWarmCost", serialize_with = "crate::num::f64")]
    pub cache_warm_cost: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationGetUsageResult {
    pub own: ConversationUsageSummary,
    pub subagents: ConversationUsageSummary,
    pub total: ConversationUsageSummary,
    #[contract(int, range(min = 0))]
    #[serde(rename = "subagentCount")]
    pub subagent_count: u64,
    /// Whether a compaction now would summarize anything; absent when unknown.
    #[serde(
        rename = "compactable",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub compactable: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationPreviewSystemPromptParamsVariant0 {
    #[contract(len(min = 1))]
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConversationPreviewSystemPromptParamsVariant1Config {
    #[serde(
        rename = "systemPrompt",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub system_prompt: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[contract(check = "agent::instructions")]
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub instructions: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[serde(
        rename = "workingDirectory",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub working_directory: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationPreviewSystemPromptParamsVariant1 {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub overrides: LeadSettingsOverrides,
    #[serde(
        rename = "agentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_profile: ::std::option::Option<ProfileTarget>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub config: ::std::option::Option<ConversationPreviewSystemPromptParamsVariant1Config>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ConversationPreviewSystemPromptParams {
    Variant0(ConversationPreviewSystemPromptParamsVariant0),
    Variant1(ConversationPreviewSystemPromptParamsVariant1),
}
impl ::std::convert::From<ConversationPreviewSystemPromptParamsVariant0>
    for ConversationPreviewSystemPromptParams
{
    fn from(value: ConversationPreviewSystemPromptParamsVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConversationPreviewSystemPromptParamsVariant1>
    for ConversationPreviewSystemPromptParams
{
    fn from(value: ConversationPreviewSystemPromptParamsVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PreviewToolDefinition {
    pub name: ::std::string::String,
    pub description: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub parameters: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum ConversationPreviewSystemPromptResult {
    #[contract(strict)]
    #[serde(rename = "available")]
    Available {
        #[serde(rename = "systemPrompt")]
        system_prompt: ::std::string::String,
        tools: ::std::vec::Vec<PreviewToolDefinition>,
        resolution: AgentResolution,
    },
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable {
        #[contract(items(min = 1))]
        diagnostics: ::std::vec::Vec<ConfigurationDiagnostic>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AsyncBashLogsParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "bashId")]
    pub bash_id: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub offset: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0, max = 65536))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub limit: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AsyncBashLogsResultPage {
    pub text: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub offset: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "nextOffset")]
    pub next_offset: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "totalBytes")]
    pub total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AsyncBashLogsResult {
    pub bash: AsyncBash,
    pub page: AsyncBashLogsResultPage,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InteractionResolveParams {
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::string::String,
    #[serde(rename = "resolutionRequestId")]
    pub resolution_request_id: ::std::string::String,
    pub resolution: InteractionResolution,
}

string_enum!(Layer {
    User = "user",
    Project = "project",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConfigureConversationRequestPatch {
    #[serde(
        rename = "systemPrompt",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub system_prompt: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[contract(check = "agent::instructions")]
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub instructions: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[serde(
        rename = "workingDirectory",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub working_directory: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigureConversationRequest {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub patch: ConfigureConversationRequestPatch,
}

string_enum!(AssetCategory {
    Payload = "payload",
    Report = "report",
    Image = "image",
    Plan = "plan",
    BashOutput = "bash_output",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct Asset {
    pub id: ::std::string::String,
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "eventId")]
    pub event_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "asyncBashId")]
    pub async_bash_id: ::std::option::Option<::std::string::String>,
    pub category: AssetCategory,
    #[contract(len(min = 1), check = "core::asset_path")]
    #[serde(rename = "logicalPath")]
    pub logical_path: ::std::string::String,
    pub digest: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "byteLength")]
    pub byte_length: u64,
    #[serde(rename = "mediaType")]
    pub media_type: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
}

string_enum!(AnchorOverflowKind {
    Request = "request",
    Assignment = "assignment",
    Steering = "steering",
    Plan = "plan",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AnchorOverflow {
    #[serde(rename = "sourceEntryId")]
    pub source_entry_id: ::std::string::String,
    pub kind: AnchorOverflowKind,
}

string_enum!(CheckpointAnchorKind {
    Request = "request",
    Assignment = "assignment",
    Steering = "steering",
    Plan = "plan",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CheckpointAnchor {
    #[serde(rename = "sourceEntryId")]
    pub source_entry_id: ::std::string::String,
    pub kind: CheckpointAnchorKind,
    pub text: ::std::string::String,
}

string_enum!(CompactionAccountingScope {
    Conversation = "conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CompactionAccounting {
    #[serde(rename = "estimatorVersion")]
    pub estimator_version: crate::lit::Int<1>,
    pub scope: CompactionAccountingScope,
    #[contract(int, range(min = 0))]
    #[serde(rename = "summaryTokens")]
    pub summary_tokens: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "retainedTokens")]
    pub retained_tokens: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "retainedMessages")]
    pub retained_messages: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "retentionTarget")]
    pub retention_target: u64,
    #[serde(rename = "retentionBudgetExceeded")]
    pub retention_budget_exceeded: bool,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "summaryTarget")]
    pub summary_target: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "summaryCeiling")]
    pub summary_ceiling: u64,
    #[serde(rename = "summaryRepaired")]
    pub summary_repaired: bool,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "anchorTokens",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub anchor_tokens: ::std::option::Option<u64>,
    #[serde(
        rename = "anchorOverflow",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub anchor_overflow: ::std::option::Option<::std::vec::Vec<AnchorOverflow>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationConfig {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub model: ModelSelection,
    #[serde(rename = "reasoningLevel")]
    pub reasoning_level: ThinkingLevel,
    #[serde(rename = "systemPrompt")]
    pub system_prompt: ::std::option::Option<::std::string::String>,
    #[contract(check = "agent::instructions")]
    pub instructions: ::std::option::Option<::std::string::String>,
    #[serde(rename = "permissionRuleSetId")]
    pub permission_rule_set_id: ::std::string::String,
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(rename = "agentProfile")]
    pub agent_profile: ::std::string::String,
    #[serde(rename = "workingDirectory")]
    pub working_directory: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationContext {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(
        rename = "systemPrompt",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub system_prompt: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[contract(check = "agent::instructions")]
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub instructions: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[serde(rename = "workingDirectory")]
    pub working_directory: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum AssistantContent {
    #[serde(rename = "text")]
    Text {
        text: ::std::string::String,
        #[serde(
            rename = "textSignature",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        text_signature: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "thinking")]
    Thinking {
        thinking: ::std::string::String,
        #[serde(
            rename = "thinkingSignature",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        thinking_signature: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        redacted: ::std::option::Option<bool>,
    },
    #[serde(rename = "toolCall")]
    ToolCall {
        id: ::std::string::String,
        name: ::std::string::String,
        #[serde(serialize_with = "crate::num::js")]
        arguments: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
        #[serde(
            rename = "argumentsError",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        arguments_error: ::std::option::Option<::std::string::String>,
        #[serde(
            rename = "thoughtSignature",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        thought_signature: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        namespace: ::std::option::Option<::std::string::String>,
    },
}

string_enum!(AssistantMessagePayloadStopReason {
    Pending = "pending",
    Stop = "stop",
    Length = "length",
    ToolUse = "toolUse",
    Error = "error",
    Aborted = "aborted",
    Deferred = "deferred",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AssistantMessagePayload {
    pub content: ::std::vec::Vec<AssistantContent>,
    pub usage: Usage,
    #[serde(rename = "stopReason")]
    pub stop_reason: AssistantMessagePayloadStopReason,
    pub api: ::std::string::String,
    pub provider: ::std::string::String,
    pub model: ::std::string::String,
    #[serde(
        rename = "errorMessage",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub error_message: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "responseModel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub response_model: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "responseId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub response_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "providerThinkingLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub provider_thinking_level: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "rawStopReason",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub raw_stop_reason: ::std::option::Option<::std::string::String>,
}

string_enum!(CoreConversationEventUserMessageLlmRepresentation {
    User = "user",
});

string_enum!(CoreConversationEventAssistantMessageLlmRepresentation {
    Assistant = "assistant",
});

string_enum!(CoreConversationEventSystemEventLlmRepresentation {
    None = "none",
    User = "user",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum ToolCallResponsePayloadAgentProjectionItem {
    #[serde(rename = "text")]
    Text {
        text: ::std::string::String,
        #[serde(
            rename = "textSignature",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        text_signature: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "image")]
    Image {
        #[serde(rename = "assetId")]
        asset_id: ::std::string::String,
        #[serde(rename = "mimeType")]
        mime_type: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ToolCallResponsePayload {
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::string::String,
    #[serde(rename = "providerCallId")]
    pub provider_call_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "toolName")]
    pub tool_name: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub arguments: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub origin: ToolCallOrigin,
    #[serde(rename = "assistantEventId")]
    pub assistant_event_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "contentIndex")]
    pub content_index: ::std::option::Option<u64>,
    pub outcome: ToolCallOutcome,
    #[contract(datetime)]
    #[serde(
        rename = "startedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub started_at: ::std::option::Option<::std::string::String>,
    #[serde(rename = "agentProjection")]
    pub agent_projection: ::std::vec::Vec<ToolCallResponsePayloadAgentProjectionItem>,
    #[serde(
        rename = "agentProjectionSnapshot",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_projection_snapshot: ::std::option::Option<AgentProjectionSnapshot>,
    #[serde(rename = "userProjection")]
    pub user_projection: ToolUserProjection,
    pub supervision: ::std::option::Option<Supervision>,
    #[serde(rename = "interactionResolution")]
    pub interaction_resolution: ::std::option::Option<InteractionResolution>,
    #[serde(rename = "resolutionRequestId")]
    pub resolution_request_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "assetIds")]
    pub asset_ids: ::std::vec::Vec<::std::string::String>,
}

string_enum!(CoreConversationEventCompactionLlmRepresentation {
    User = "user",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(check = "core::conversation_event")]
#[serde(tag = "type")]
pub enum CoreConversationEvent {
    #[contract(tag_at = 7)]
    #[serde(rename = "user_message")]
    UserMessage {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: CoreConversationEventUserMessageLlmRepresentation,
        payload: UserMessagePayload,
    },
    #[contract(tag_at = 7)]
    #[serde(rename = "assistant_message")]
    AssistantMessage {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: CoreConversationEventAssistantMessageLlmRepresentation,
        payload: AssistantMessagePayload,
    },
    #[contract(tag_at = 7)]
    #[serde(rename = "system_event")]
    SystemEvent {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: CoreConversationEventSystemEventLlmRepresentation,
        payload: SystemEventPayload,
    },
    #[contract(tag_at = 7)]
    #[serde(rename = "tool_call_response")]
    ToolCallResponse {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: LlmRepresentation,
        payload: ToolCallResponsePayload,
    },
    #[contract(tag_at = 7)]
    #[serde(rename = "compaction")]
    Compaction {
        id: ::std::string::String,
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[contract(int, range(gt = 0))]
        sequence: u64,
        #[serde(rename = "previousEventId")]
        previous_event_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "turnId")]
        turn_id: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputId")]
        input_id: ::std::option::Option<::std::string::String>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[serde(rename = "llmRepresentation")]
        llm_representation: CoreConversationEventCompactionLlmRepresentation,
        payload: CompactionPayload,
    },
}

string_enum!(ExecutionTransition {
    Started = "started",
    Waiting = "waiting",
    Retrying = "retrying",
    Completed = "completed",
    Failed = "failed",
    Cancelled = "cancelled",
    Interrupted = "interrupted",
});

string_enum!(ImageContentType {
    Image = "image",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ImageContent {
    #[serde(rename = "type")]
    pub type_: ImageContentType,
    pub data: ::std::string::String,
    #[serde(rename = "mimeType")]
    pub mime_type: ::std::string::String,
}

string_enum!(TextContentType {
    Text = "text",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct TextContent {
    #[serde(rename = "type")]
    pub type_: TextContentType,
    pub text: ::std::string::String,
    #[serde(
        rename = "textSignature",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub text_signature: ::std::option::Option<::std::string::String>,
}

string_enum!(ThinkingContentType {
    Thinking = "thinking",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ThinkingContent {
    #[serde(rename = "type")]
    pub type_: ThinkingContentType,
    pub thinking: ::std::string::String,
    #[serde(
        rename = "thinkingSignature",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub thinking_signature: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub redacted: ::std::option::Option<bool>,
}

string_enum!(ToolCallContentType {
    ToolCall = "toolCall",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ToolCallContent {
    #[serde(rename = "type")]
    pub type_: ToolCallContentType,
    pub id: ::std::string::String,
    pub name: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub arguments: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    #[serde(
        rename = "argumentsError",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub arguments_error: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "thoughtSignature",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub thought_signature: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub namespace: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ScratchNote {
    pub id: ::std::string::String,
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub title: ::std::string::String,
    pub content: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

string_enum!(ConfigurationBlockedInteractionKind {
    ConfigurationBlocked = "configuration_blocked",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationBlockedInteraction {
    pub kind: ConfigurationBlockedInteractionKind,
    pub request: ConfigurationBlockedRequest,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub resolution: ::std::option::Option<ConfigurationBlockedResolution>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "resolutionRequestId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub resolution_request_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ToolAdmissionEvidence {
    pub binding: ToolApprovalBinding,
    #[contract(each(int, range(min = 0, max = 9007199254740991)))]
    #[serde(rename = "requestGenerations")]
    pub request_generations: crate::Record<u64>,
    #[contract(each(int, range(min = 0, max = 9007199254740991)))]
    #[serde(rename = "policyGenerations")]
    pub policy_generations: crate::Record<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConfigurationReviewSnapshot {
    #[contract(items(max = 512), each(len(max = 2048)))]
    pub items: ::std::vec::Vec<::std::string::String>,
}

string_enum!(TrustedResourceKind {
    PromptSuggestion = "prompt_suggestion",
    PromptTemplate = "prompt_template",
    Permissions = "permissions",
    Capabilities = "capabilities",
    PermissionRuleSet = "permission_rule_set",
    AgentProfile = "agent_profile",
    Skill = "skill",
    Extension = "extension",
    McpServer = "mcp_server",
});

string_enum!(TrustedResourceStatus {
    Trusted = "trusted",
    Rejected = "rejected",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum TrustDecisionGrants {
    Variant0(ExtensionGrantSnapshot),
    Variant1(McpGrantSnapshot),
    Variant2(ConfigurationReviewSnapshot),
}
impl ::std::convert::From<ExtensionGrantSnapshot> for TrustDecisionGrants {
    fn from(value: ExtensionGrantSnapshot) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<McpGrantSnapshot> for TrustDecisionGrants {
    fn from(value: McpGrantSnapshot) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<ConfigurationReviewSnapshot> for TrustDecisionGrants {
    fn from(value: ConfigurationReviewSnapshot) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct TrustDecision {
    pub kind: TrustedResourceKind,
    #[serde(rename = "projectId")]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "resourceKey")]
    pub resource_key: ::std::string::String,
    pub name: ::std::option::Option<::std::string::String>,
    #[contract(regex = "^sha256:[0-9a-f]+$", message = "Expected sha256:<hex>")]
    #[serde(rename = "contentDigest")]
    pub content_digest: ::std::string::String,
    pub status: TrustedResourceStatus,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub grants: ::std::option::Option<::std::option::Option<TrustDecisionGrants>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum TrustedResourceGrants {
    Variant0(ExtensionGrantSnapshot),
    Variant1(McpGrantSnapshot),
    Variant2(ConfigurationReviewSnapshot),
}
impl ::std::convert::From<ExtensionGrantSnapshot> for TrustedResourceGrants {
    fn from(value: ExtensionGrantSnapshot) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<McpGrantSnapshot> for TrustedResourceGrants {
    fn from(value: McpGrantSnapshot) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<ConfigurationReviewSnapshot> for TrustedResourceGrants {
    fn from(value: ConfigurationReviewSnapshot) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(check = "core::trusted_resource")]
pub struct TrustedResource {
    pub id: ::std::string::String,
    pub kind: TrustedResourceKind,
    #[serde(rename = "projectId")]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "resourceKey")]
    pub resource_key: ::std::string::String,
    pub name: ::std::option::Option<::std::string::String>,
    #[contract(regex = "^sha256:[0-9a-f]+$", message = "Expected sha256:<hex>")]
    #[serde(rename = "contentDigest")]
    pub content_digest: ::std::string::String,
    pub status: TrustedResourceStatus,
    pub grants: ::std::option::Option<TrustedResourceGrants>,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

pub type ConversationSummaryStatus = ConversationStatus;

pub type ConversationSummaryReferencesItem = ConversationReference;

pub type ConversationSummaryReferencesItemRelationship = ConversationReferenceRelationship;

pub type ToolCallInteraction = Interaction;

pub type ConversationEventToolCallResponsePayloadOrigin = ToolCallOrigin;

pub type ConversationEventToolCallResponsePayloadOutcome = ToolCallOutcome;

pub type EventTreeNodeType = ConversationEventType;

pub type StoredToolResultEntriesItemKind = FileEntryKind;

pub type ConversationCreateParamsAgentProfile = ProfileTarget;

pub type ConversationConfigureParams = ConfigureConversationRequest;

pub type ProjectCreateResult = Project;

pub type ConversationCreateResult = ConversationSnapshot;

pub type ConversationGetSnapshotResult = ConversationSnapshot;

pub type ConversationForkResult = ConversationSnapshot;

pub type ProjectUpdateResult = Project;

pub type ConversationSummaryPendingInputVariant0Kind = ConversationSummaryPendingInputKind;
