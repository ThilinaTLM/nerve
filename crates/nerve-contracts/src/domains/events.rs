#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct EventEnvelope {
    #[contract(int, range(gt = 0), safe)]
    pub seq: u64,
    #[contract(starts_with = "evt_")]
    pub id: ::std::string::String,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "type")]
    pub type_: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub data: ::serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct NotifyEvent {
    #[contract(starts_with = "evt_")]
    pub id: ::std::string::String,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "type")]
    pub type_: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub data: ::serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationChangedNotice {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub summary: ConversationSummary,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationDeletedNotice {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationHeadNotice {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "headEventId")]
    pub head_event_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationLiveNotice {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub delta: LiveDelta,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationToolCallNoticeToolCallVariant1 {
    pub id: ::std::string::String,
    pub removed: crate::lit::True,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ConversationToolCallNoticeToolCall {
    Variant0(ToolCall),
    Variant1(ConversationToolCallNoticeToolCallVariant1),
}
impl ::std::convert::From<ToolCall> for ConversationToolCallNoticeToolCall {
    fn from(value: ToolCall) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConversationToolCallNoticeToolCallVariant1>
    for ConversationToolCallNoticeToolCall
{
    fn from(value: ConversationToolCallNoticeToolCallVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationToolCallNotice {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "toolCall")]
    pub tool_call: ConversationToolCallNoticeToolCall,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationQueueNotice {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub queue: ::std::vec::Vec<QueuedInput>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationAsyncBashNotice {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "asyncBash")]
    pub async_bash: ::std::vec::Vec<AsyncBash>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationCompactionNotice {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub compaction: CompactionOperation,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentConfigurationChangedNotice {
    pub scope: AgentScope,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConversationDefaultsChangedNotice {
    pub scope: PreferenceScope,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationUpdatedNotice {
    pub snapshot: ApplicationConfigurationSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BackgroundJobsChangedNotice {
    pub job: BackgroundJob,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SpeechChangedNotice {
    pub status: SpeechStatusType,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PacksChangedNotice {
    pub pack: PackState,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccessTunnelChangedNotice {
    pub status: TunnelStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccessIrohChangedNotice {
    pub status: IrohStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ActivityUpdatedNotice {
    pub activity: Activity,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub removed: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorkspaceChangedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    #[contract(items(max = 512), each(len(min = 1, max = 1024)))]
    pub repos: ::std::vec::Vec<::std::string::String>,
    #[contract(items(max = 512), each(len(min = 1, max = 1024)))]
    pub detail: ::std::vec::Vec<::std::string::String>,
}

string_enum!(FilesystemProjectChangedNoticeRefreshCause {
    UncertainPoll = "uncertain_poll",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectChangedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub generation: u64,
    #[contract(items(max = 256), each(len(max = 4096)))]
    pub directories: ::std::vec::Vec<::std::string::String>,
    #[serde(rename = "fullRefreshRequired")]
    pub full_refresh_required: bool,
    #[serde(
        rename = "refreshCause",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub refresh_cause: ::std::option::Option<FilesystemProjectChangedNoticeRefreshCause>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrChangedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    #[contract(items(max = 200), each(int, range(gt = 0)))]
    pub changed: ::std::vec::Vec<u64>,
    #[contract(items(max = 200), each(int, range(gt = 0)))]
    pub removed: ::std::vec::Vec<u64>,
    #[contract(items(max = 200), each(int, range(gt = 0)))]
    #[serde(rename = "checksChanged")]
    pub checks_changed: ::std::vec::Vec<u64>,
    pub status: GithubPrSyncStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubIssueChangedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    #[contract(items(max = 200), each(int, range(gt = 0)))]
    pub changed: ::std::vec::Vec<u64>,
    #[contract(items(max = 200), each(int, range(gt = 0)))]
    pub removed: ::std::vec::Vec<u64>,
    pub status: GithubPrSyncStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationDecidedNotice {
    pub target: ConfigurationReviewTarget,
    pub state: TrustState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct SettingsUpdatedNotice {
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct McpChangedNotice {
    pub scope: McpTarget,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ExtensionsChangedNotice {
    pub scope: ExtensionTarget,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccountsChangedNotice {
    pub kind: ::std::string::String,
    #[serde(rename = "accountId")]
    pub account_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccountsHealthChangedNotice {
    pub kind: ::std::string::String,
    #[serde(rename = "accountId")]
    pub account_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProvidersCatalogChangedNotice {
    pub provider: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AuthProvidersChangedNotice {
    pub provider: ::std::string::String,
}

string_enum!(ConversationEventNoticeUserMessageLlmRepresentation {
    User = "user",
});

string_enum!(ConversationEventNoticeAssistantMessageLlmRepresentation {
    Assistant = "assistant",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum ConversationEventNoticeAssistantMessagePayloadContentItem {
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

string_enum!(ConversationEventNoticeAssistantMessagePayloadStopReason {
    Pending = "pending",
    Stop = "stop",
    Length = "length",
    ToolUse = "toolUse",
    Error = "error",
    Aborted = "aborted",
    Deferred = "deferred",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationEventNoticeAssistantMessagePayload {
    pub content: ::std::vec::Vec<ConversationEventNoticeAssistantMessagePayloadContentItem>,
    pub usage: Usage,
    #[serde(rename = "stopReason")]
    pub stop_reason: ConversationEventNoticeAssistantMessagePayloadStopReason,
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

string_enum!(ConversationEventNoticeSystemEventLlmRepresentation {
    None = "none",
    User = "user",
});

string_enum!(ConversationEventNoticeCompactionLlmRepresentation {
    User = "user",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationEventNoticeToolCallResponsePayload {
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
pub enum ConversationEventNotice {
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
        llm_representation: ConversationEventNoticeUserMessageLlmRepresentation,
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
        llm_representation: ConversationEventNoticeAssistantMessageLlmRepresentation,
        payload: ConversationEventNoticeAssistantMessagePayload,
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
        llm_representation: ConversationEventNoticeSystemEventLlmRepresentation,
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
        llm_representation: ConversationEventNoticeCompactionLlmRepresentation,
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
        payload: ConversationEventNoticeToolCallResponsePayload,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationConfigNotice {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub config: ConversationHistoryConfig,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "domains::suggestion_scope")]
pub struct PromptSuggestionsEnabledUpdatedNotice {
    #[contract(len(min = 1))]
    #[serde(rename = "definitionKey")]
    pub definition_key: ::std::string::String,
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub scope: ::std::option::Option<Layer>,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionsCreatedNotice {
    #[contract(len(min = 1))]
    #[serde(rename = "definitionKey")]
    pub definition_key: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[serde(rename = "sourceKind")]
    pub source_kind: PromptSuggestionSourceKind,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct AgentProfilesChangedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchCreatedNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchStartedNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchReadyNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchStopRequestedNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchCompletedNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchFailedNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchTimedOutNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchReadinessFailedNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchCancelledNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchUpdatedNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchRuntimeUpdatedNotice {
    pub launch: LaunchRecord,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchRemovedNotice {
    #[contract(starts_with = "launch_")]
    #[serde(rename = "launchId")]
    pub launch_id: ::std::string::String,
}

string_enum!(LaunchOutputNoticeStream {
    Stdout = "stdout",
    Stderr = "stderr",
    Combined = "combined",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchOutputNotice {
    #[contract(starts_with = "launch_")]
    #[serde(rename = "launchId")]
    pub launch_id: ::std::string::String,
    pub stream: LaunchOutputNoticeStream,
    #[contract(len(max = 16384))]
    pub text: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ScratchNoteChangedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchCatalogChangedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub revision: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectConfigurationHealthNotice {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub issues: ::std::vec::Vec<ProjectConfigurationIssue>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectCreatedNotice {
    pub project: ProjectRecord,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectDeletedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ProjectPermissionsUpdatedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub permissions: ProjectPermissions,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectConversationsPrunedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub strategy: PruneStrategy,
    #[contract(int, range(min = 0))]
    #[serde(rename = "removedConversationCount")]
    pub removed_conversation_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "removedLaunchCount")]
    pub removed_launch_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "skippedActiveAgentCount")]
    pub skipped_active_agent_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "skippedActiveLaunchCount")]
    pub skipped_active_launch_count: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccessDevicePairedNotice {
    pub device: Device,
}

string_enum!(AccessDeviceRevokedNoticeReason {
    Revoked = "revoked",
    Logout = "logout",
    All = "all",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccessDeviceRevokedNotice {
    #[serde(rename = "deviceId")]
    pub device_id: ::std::string::String,
    pub reason: AccessDeviceRevokedNoticeReason,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AuthOauthLoginSucceededNotice {
    #[contract(len(min = 1, max = 128))]
    pub provider: ::std::string::String,
    pub flow: OAuthFlowInfo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AuthOauthLoginFailedNotice {
    #[contract(len(min = 1, max = 128))]
    pub provider: ::std::string::String,
    pub flow: OAuthFlowInfo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AuthOauthFlowUpdatedNotice {
    pub flow: OAuthFlowInfo,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AuthCredentialDeletedNotice {
    #[contract(len(min = 1, max = 128))]
    pub provider: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SecretsProviderKeySetNotice {
    #[contract(len(min = 1, max = 128))]
    pub provider: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SecretsProviderKeyDeletedNotice {
    #[contract(len(min = 1, max = 128))]
    pub provider: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ExtensionsStoreChangedNotice {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub key: ::std::string::String,
    #[contract(int, range(gt = 0))]
    pub revision: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DaemonStartedNotice {
    #[contract(starts_with = "daemon_")]
    #[serde(rename = "daemonId")]
    pub daemon_id: ::std::string::String,
    #[contract(int, range(gt = 0), safe)]
    pub pid: u64,
    #[contract(len(min = 1, max = 253))]
    pub host: ::std::string::String,
    #[contract(int, range(gt = 0, max = 65535))]
    pub port: u64,
    #[contract(len(min = 1, max = 4096))]
    #[serde(rename = "dataDir")]
    pub data_dir: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DaemonStoppedNotice {
    #[contract(starts_with = "daemon_")]
    #[serde(rename = "daemonId")]
    pub daemon_id: ::std::string::String,
    #[contract(len(min = 1, max = 32))]
    pub signal: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct TranscriptionChangedNotice {
    pub dictation: DictationState,
    pub engine: TranscriptionEngineStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompletionChangedNotice {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    pub revision: u64,
}

string_enum!(PublicEventName {
    ConversationDefaultsChanged = "conversationDefaults.changed",
    AgentConfigurationChanged = "agentConfiguration.changed",
    ConversationEvent = "conversation.event",
    ConversationHead = "conversation.head",
    ConversationChanged = "conversation.changed",
    ConversationDeleted = "conversation.deleted",
    ConversationConfig = "conversation.config",
    ConversationToolCall = "conversation.toolCall",
    ConversationQueue = "conversation.queue",
    ConversationAsyncBash = "conversation.asyncBash",
    ConversationCompaction = "conversation.compaction",
    ConversationLive = "conversation.live",
    PromptSuggestionsEnabledUpdated = "prompt_suggestions.enabled_updated",
    PromptSuggestionsCreated = "prompt_suggestions.created",
    PromptTemplatesChanged = "promptTemplates.changed",
    AgentProfilesChanged = "agentProfiles.changed",
    LaunchCreated = "launch.created",
    LaunchStarted = "launch.started",
    LaunchReady = "launch.ready",
    LaunchStopRequested = "launch.stop_requested",
    LaunchCompleted = "launch.completed",
    LaunchFailed = "launch.failed",
    LaunchTimedOut = "launch.timed_out",
    LaunchReadinessFailed = "launch.readiness_failed",
    LaunchCancelled = "launch.cancelled",
    LaunchUpdated = "launch.updated",
    LaunchRuntimeUpdated = "launch.runtime_updated",
    LaunchRemoved = "launch.removed",
    LaunchOutput = "launch.output",
    ScratchNoteChanged = "scratchNote.changed",
    LaunchCatalogChanged = "launchCatalog.changed",
    FilesystemProjectChanged = "filesystem.project.changed",
    GitWorkspaceChanged = "git.workspace.changed",
    GithubPrChanged = "github.pr.changed",
    GithubIssueChanged = "github.issue.changed",
    ProjectConfigurationHealth = "project.configuration.health",
    ProjectCreated = "project.created",
    ProjectDeleted = "project.deleted",
    ProjectPermissionsUpdated = "project.permissions.updated",
    ProjectConversationsPruned = "project.conversations.pruned",
    SettingsUpdated = "settings.updated",
    ApplicationConfigurationUpdated = "applicationConfiguration.updated",
    AccessDevicePaired = "access.device_paired",
    AccessDeviceRevoked = "access.device_revoked",
    AccessTunnelChanged = "access.tunnel_changed",
    ProvidersCatalogChanged = "providers.catalog_changed",
    AuthProvidersChanged = "auth.providers_changed",
    AuthOauthLoginSucceeded = "auth.oauth_login_succeeded",
    AuthOauthLoginFailed = "auth.oauth_login_failed",
    AuthOauthFlowUpdated = "auth.oauth_flow_updated",
    AccountsChanged = "accounts.changed",
    AccountsHealthChanged = "accounts.health_changed",
    AuthCredentialDeleted = "auth.credential_deleted",
    SecretsProviderKeySet = "secrets.provider_key_set",
    SecretsProviderKeyDeleted = "secrets.provider_key_deleted",
    ExtensionsChanged = "extensions.changed",
    ExtensionsPanelsChanged = "extensions.panels.changed",
    ExtensionsStoreChanged = "extensions.store.changed",
    McpChanged = "mcp.changed",
    ConfigurationDecided = "configuration.decided",
    DaemonStarted = "daemon.started",
    DaemonStopped = "daemon.stopped",
    MaintenanceUpdated = "maintenance.updated",
    ActivityUpdated = "activity.updated",
    BackgroundJobsChanged = "backgroundJobs.changed",
    PacksChanged = "packs.changed",
    SpeechChanged = "speech.changed",
    TranscriptionChanged = "transcription.changed",
    CompletionChanged = "completion.changed",
    UsageSubscriptionUpdated = "usage.subscription.updated",
});

pub type AgentConfigurationChangedNoticeScope = AgentScope;

pub type MaintenanceUpdatedNotice = StorageCleanupResult;
