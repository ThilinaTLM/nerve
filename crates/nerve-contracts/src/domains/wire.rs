#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(NerveMessageProtocol {
    Nerve = "nerve",
});

string_enum!(PeerRole {
    WorkbenchServer = "workbench_server",
    Ui = "ui",
    DesktopShell = "desktop_shell",
    Cli = "cli",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PeerDescriptor {
    pub role: PeerRole,
    #[contract(len(min = 1, max = 256))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "instanceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub instance_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum NerveMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for NerveMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for NerveMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for NerveMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct NerveMessage {
    pub protocol: NerveMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    #[contract(
        len(min = 1, max = 128),
        regex = r#"^[a-z][a-z0-9]*(?:\.[a-z][a-z0-9]*)*$"#
    )]
    pub kind: ::std::string::String,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<crate::Record<::std::option::Option<NerveMessageMetaValue>>>,
    #[serde(serialize_with = "crate::num::js")]
    pub data: ::serde_json::Value,
}

string_enum!(HelloDataEncodingsItem {
    Json = "json",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct BatchPreferences {
    #[contract(int, range(gt = 0), safe)]
    #[serde(
        rename = "maxEvents",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_events: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0), safe)]
    #[serde(
        rename = "maxBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_bytes: ::std::option::Option<u64>,
    #[contract(int, range(min = 0), safe)]
    #[serde(
        rename = "maxDelayMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_delay_ms: ::std::option::Option<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct HelloDataPreferences {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub batch: ::std::option::Option<BatchPreferences>,
    #[contract(int, range(gt = 0), safe)]
    #[serde(
        rename = "heartbeatIntervalMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub heartbeat_interval_ms: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HelloData {
    #[serde(rename = "requestedVersion")]
    pub requested_version: crate::lit::Int<1>,
    #[contract(each(len(min = 1, max = 128)))]
    pub capabilities: ::std::vec::Vec<::std::string::String>,
    #[contract(each(len(min = 1, max = 128)))]
    #[serde(
        rename = "requiredCapabilities",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub required_capabilities: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(items(min = 1))]
    pub encodings: ::std::vec::Vec<HelloDataEncodingsItem>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub preferences: ::std::option::Option<HelloDataPreferences>,
}

string_enum!(WelcomeDataEncoding {
    Json = "json",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProtocolLimits {
    #[contract(int, range(gt = 0), safe)]
    #[serde(rename = "maxMessageBytes")]
    pub max_message_bytes: u64,
    #[contract(int, range(gt = 0), safe)]
    #[serde(rename = "maxBatchEvents")]
    pub max_batch_events: u64,
    #[contract(int, range(gt = 0), safe)]
    #[serde(rename = "maxBatchBytes")]
    pub max_batch_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct WelcomeDataHeartbeat {
    #[contract(int, range(gt = 0), safe)]
    #[serde(rename = "intervalMs")]
    pub interval_ms: u64,
    #[contract(int, range(gt = 0), safe)]
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct WelcomeData {
    #[contract(len(min = 1))]
    #[serde(rename = "sessionId")]
    pub session_id: ::std::string::String,
    #[serde(rename = "acceptingPeer")]
    pub accepting_peer: PeerDescriptor,
    #[serde(rename = "acceptedVersion")]
    pub accepted_version: crate::lit::Int<1>,
    #[contract(each(len(min = 1, max = 128)))]
    pub capabilities: ::std::vec::Vec<::std::string::String>,
    pub encoding: WelcomeDataEncoding,
    pub limits: ProtocolLimits,
    pub heartbeat: WelcomeDataHeartbeat,
}

string_enum!(ReadyPeerStatus {
    Booting = "booting",
    Ready = "ready",
    Degraded = "degraded",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ReadyData {
    #[contract(len(min = 1))]
    #[serde(rename = "sessionId")]
    pub session_id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub status: ::std::option::Option<ReadyPeerStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HeartbeatData {
    #[contract(len(min = 1))]
    #[serde(rename = "sessionId")]
    pub session_id: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "sentAt")]
    pub sent_at: ::std::string::String,
}

string_enum!(GoodbyeDataReason {
    ClientClosing = "client_closing",
    ServerShutdown = "server_shutdown",
    RestartRequired = "restart_required",
    AuthExpired = "auth_expired",
    ProtocolError = "protocol_error",
    IdleTimeout = "idle_timeout",
    ResyncRequired = "resync_required",
    Other = "other",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct GoodbyeData {
    #[contract(len(min = 1))]
    #[serde(
        rename = "sessionId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub session_id: ::std::option::Option<::std::string::String>,
    pub reason: GoodbyeDataReason,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0), safe)]
    #[serde(
        rename = "retryAfterMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub retry_after_ms: ::std::option::Option<u64>,
}

string_enum!(RequestDataMethod {
    AgentConfigurationGet = "agentConfiguration.get",
    AgentConfigurationSave = "agentConfiguration.save",
    AgentConfigurationGetEffective = "agentConfiguration.getEffective",
    AgentConfigurationResolveProject = "agentConfiguration.resolveProject",
    ConversationDefaultsGet = "conversationDefaults.get",
    ConversationDefaultsSave = "conversationDefaults.save",
    ConversationPreviewAgentProfile = "conversation.previewAgentProfile",
    ToolCallGetDetails = "toolCall.getDetails",
    ProjectCreate = "project.create",
    ProjectList = "project.list",
    ProjectGet = "project.get",
    ProjectUpdate = "project.update",
    ProjectDelete = "project.delete",
    ConversationCreate = "conversation.create",
    ConversationList = "conversation.list",
    ConversationGetSnapshot = "conversation.getSnapshot",
    ConversationGetUsage = "conversation.getUsage",
    ConversationPreviewSystemPrompt = "conversation.previewSystemPrompt",
    ConversationGetHistory = "conversation.getHistory",
    ConversationGetTree = "conversation.getTree",
    ConversationGetEventsSince = "conversation.getEventsSince",
    ConversationSetAgentProfile = "conversation.setAgentProfile",
    ConversationConfigure = "conversation.configure",
    ConversationUpdate = "conversation.update",
    ConversationSelectHead = "conversation.selectHead",
    ConversationFork = "conversation.fork",
    ConversationCompact = "conversation.compact",
    ConversationCancelCompaction = "conversation.cancelCompaction",
    ConversationDelete = "conversation.delete",
    ConversationPause = "conversation.pause",
    ConversationResume = "conversation.resume",
    ConversationRetryResponse = "conversation.retryResponse",
    ConversationStop = "conversation.stop",
    ConversationForcePush = "conversation.forcePush",
    ConversationContinue = "conversation.continue",
    InputSubmit = "input.submit",
    InputCancel = "input.cancel",
    InteractionResolve = "interaction.resolve",
    AsyncBashLogs = "asyncBash.logs",
    AsyncBashCancel = "asyncBash.cancel",
    ModelList = "model.list",
    PermissionRuleSetList = "permissionRuleSet.list",
    PermissionConfigurationGet = "permission.configuration.get",
    PermissionRuleSave = "permission.rule.save",
    PermissionRuleDelete = "permission.rule.delete",
    SkillList = "skill.list",
    ConfigurationAttention = "configuration.attention",
    ConfigurationReview = "configuration.review",
    ConfigurationDecide = "configuration.decide",
    SkillReview = "skill.review",
    ToolList = "tool.list",
    ProjectConfigurationHealth = "project.configuration.health",
    ProjectConfigurationResolve = "project.configuration.resolve",
    ProjectOpenEditor = "project.openEditor",
    ProjectOpenTerminal = "project.openTerminal",
    PromptSuggestionListForProject = "promptSuggestion.listForProject",
    PromptSuggestionStatusesList = "promptSuggestion.statuses.list",
    PromptSuggestionProjectFileTrust = "promptSuggestion.projectFile.trust",
    PromptSuggestionEnabledUpdate = "promptSuggestion.enabled.update",
    PromptSuggestionCreate = "promptSuggestion.create",
    PromptTemplateList = "promptTemplate.list",
    PromptTemplateSave = "promptTemplate.save",
    PromptTemplateDelete = "promptTemplate.delete",
    AgentConfigurationReload = "agentConfiguration.reload",
    AgentProfilesList = "agentProfiles.list",
    AgentProfilesRead = "agentProfiles.read",
    AgentProfilesSave = "agentProfiles.save",
    AgentProfilesDelete = "agentProfiles.delete",
    AgentProfilesReset = "agentProfiles.reset",
    AgentConfigurationRepairPreview = "agentConfiguration.repairPreview",
    AgentConfigurationRepairApply = "agentConfiguration.repairApply",
    ExtensionsGet = "extensions.get",
    ExtensionsSave = "extensions.save",
    ExtensionsReset = "extensions.reset",
    ExtensionsTrustProject = "extensions.trustProject",
    ExtensionsReload = "extensions.reload",
    ExtensionsPanelsEvent = "extensions.panels.event",
    ExtensionsPanelsGet = "extensions.panels.get",
    ExtensionsPanelsList = "extensions.panels.list",
    ExtensionsPanelsRestart = "extensions.panels.restart",
    ExtensionsUiContributions = "extensions.ui.contributions",
    ExtensionsUiThemes = "extensions.ui.themes",
    ExtensionsUiFileInfo = "extensions.ui.file.info",
    ExtensionsUiFileRead = "extensions.ui.file.read",
    ExtensionsUiFileWrite = "extensions.ui.file.write",
    ExtensionsUiSettingsGet = "extensions.ui.settings.get",
    ExtensionsUiProjectInfo = "extensions.ui.project.info",
    ExtensionsUiBackendCall = "extensions.ui.backend.call",
    ExtensionsUiChatStartConversation = "extensions.ui.chat.startConversation",
    ExtensionsUiStoreGet = "extensions.ui.store.get",
    ExtensionsUiStoreSet = "extensions.ui.store.set",
    ExtensionsUiStoreDelete = "extensions.ui.store.delete",
    ExtensionsUiStoreKeys = "extensions.ui.store.keys",
    ExtensionsUiReportFrameError = "extensions.ui.reportFrameError",
    McpServersList = "mcp.servers.list",
    McpServersSave = "mcp.servers.save",
    McpServersRemove = "mcp.servers.remove",
    McpServersTest = "mcp.servers.test",
    McpServersDisconnect = "mcp.servers.disconnect",
    McpServersReview = "mcp.servers.review",
    MaintenanceGet = "maintenance.get",
    MaintenanceCancel = "maintenance.cancel",
    ActivityDeleteConversation = "activity.deleteConversation",
    ActivityList = "activity.list",
    ActivityCancel = "activity.cancel",
    ActivityRetry = "activity.retry",
    ActivityDismiss = "activity.dismiss",
    ActivityClear = "activity.clear",
    BackgroundJobsList = "backgroundJobs.list",
    BackgroundJobsRunNow = "backgroundJobs.runNow",
    PacksList = "packs.list",
    PacksInstall = "packs.install",
    PacksCancel = "packs.cancel",
    PacksRemove = "packs.remove",
    SpeechStatus = "speech.status",
    SpeechUnload = "speech.unload",
    TranscriptionStatus = "transcription.status",
    TranscriptionUnload = "transcription.unload",
    AuthProvidersList = "auth.providers.list",
    AccountsList = "accounts.list",
    AccountsSave = "accounts.save",
    AccountsDelete = "accounts.delete",
    AccountsMove = "accounts.move",
    AccountsDuplicate = "accounts.duplicate",
    AccountsClearCredentials = "accounts.clearCredentials",
    AccountsSignIn = "accounts.signIn",
    AccountsHealthList = "accounts.health.list",
    AccountsTest = "accounts.test",
    CompletionSearch = "completion.search",
    CompletionSelect = "completion.select",
    FilesystemLocationsGet = "filesystem.locations.get",
    FilesystemDirectoriesCreate = "filesystem.directories.create",
    FilesystemDirectoriesList = "filesystem.directories.list",
    FilesystemProjectEntriesList = "filesystem.project.entries.list",
    FilesystemProjectMonitorSync = "filesystem.project.monitor.sync",
    FilesystemProjectMonitorClear = "filesystem.project.monitor.clear",
    FilesystemProjectRefresh = "filesystem.project.refresh",
    FilesystemProjectEntriesCreate = "filesystem.project.entries.create",
    FilesystemProjectEntriesMove = "filesystem.project.entries.move",
    FilesystemProjectEntriesCopy = "filesystem.project.entries.copy",
    FilesystemProjectEntriesDelete = "filesystem.project.entries.delete",
    FilesystemProjectEntriesTrash = "filesystem.project.entries.trash",
    FilesystemProjectPathsSearch = "filesystem.project.paths.search",
    FilesystemProjectContentSearch = "filesystem.project.content.search",
    FilesystemProjectEntriesSearch = "filesystem.project.entries.search",
    GitOperationCancel = "git.operation.cancel",
    GitOperationStart = "git.operation.start",
    GitOperationBulkStart = "git.operation.bulk.start",
    GithubIssueGet = "github.issue.get",
    GithubIssueRefresh = "github.issue.refresh",
    GithubIssueSearch = "github.issue.search",
    GithubIssueSnapshotGet = "github.issue.snapshot.get",
    GithubIssueWatchClear = "github.issue.watch.clear",
    GithubIssueWatchSync = "github.issue.watch.sync",
    GithubPrCachedList = "github.pr.cached.list",
    GitWorkspaceWatchSync = "git.workspace.watch.sync",
    GitWorkspaceWatchClear = "git.workspace.watch.clear",
    GitWorkspaceSnapshotGet = "git.workspace.snapshot.get",
    GitRepoDetailGet = "git.repo.detail.get",
    GitWorkspaceRefresh = "git.workspace.refresh",
    GitProjectFilesStatusGet = "git.project.files.status.get",
    GitBranchesList = "git.branches.list",
    GitBranchCreate = "git.branch.create",
    GitBranchSwitch = "git.branch.switch",
    GitBranchDelete = "git.branch.delete",
    GitWorktreeCreate = "git.worktree.create",
    GitWorktreeRemove = "git.worktree.remove",
    GitFileDiffGet = "git.file.diff.get",
    GitFileStage = "git.file.stage",
    GitFileUnstage = "git.file.unstage",
    GitFileDiscard = "git.file.discard",
    GitStashCreate = "git.stash.create",
    GitStashApply = "git.stash.apply",
    GitStashDrop = "git.stash.drop",
    GithubStatusGet = "github.status.get",
    GithubPrSnapshotGet = "github.pr.snapshot.get",
    GithubPrWatchSync = "github.pr.watch.sync",
    GithubPrWatchClear = "github.pr.watch.clear",
    GithubPrRefresh = "github.pr.refresh",
    GithubPrExpect = "github.pr.expect",
    GithubPrList = "github.pr.list",
    GithubPrInitialGet = "github.pr.initial.get",
    GithubPrCoreGet = "github.pr.core.get",
    GithubPrConversationGet = "github.pr.conversation.get",
    GithubPrOverviewGet = "github.pr.overview.get",
    GithubPrCommitsGet = "github.pr.commits.get",
    GithubPrChecksGet = "github.pr.checks.get",
    GithubPrFilesGet = "github.pr.files.get",
    GithubPrFileDiffGet = "github.pr.file.diff.get",
    GithubPrMerge = "github.pr.merge",
    ProviderCatalogGet = "providerCatalog.get",
    ProviderCatalogCustomUpsert = "providerCatalog.custom.upsert",
    ProviderCatalogCustomDelete = "providerCatalog.custom.delete",
    ProviderCatalogModelUpsert = "providerCatalog.model.upsert",
    ProviderCatalogModelDelete = "providerCatalog.model.delete",
    ScratchNoteList = "scratchNote.list",
    ScratchNoteCreate = "scratchNote.create",
    ScratchNoteUpdate = "scratchNote.update",
    ScratchNoteDelete = "scratchNote.delete",
    ConversationTitlesTest = "conversationTitles.test",
    SettingsGet = "settings.get",
    SettingsUpdate = "settings.update",
    ApplicationConfigurationGet = "applicationConfiguration.get",
    ApplicationConfigurationUpdate = "applicationConfiguration.update",
    StatusLatestReleaseGet = "status.latestRelease.get",
    StorageInfo = "storage.info",
    StorageUsageGet = "storage.usage.get",
    StorageCleanup = "storage.cleanup",
    LaunchDefinitionList = "launchDefinition.list",
    LaunchDefinitionCreate = "launchDefinition.create",
    LaunchDefinitionUpdate = "launchDefinition.update",
    LaunchDefinitionDelete = "launchDefinition.delete",
    LaunchFolderCreate = "launchFolder.create",
    LaunchFolderRename = "launchFolder.rename",
    LaunchFolderDelete = "launchFolder.delete",
    LaunchCatalogMove = "launchCatalog.move",
    LaunchList = "launch.list",
    LaunchStart = "launch.start",
    LaunchStartDefinition = "launch.startDefinition",
    LaunchGet = "launch.get",
    LaunchCancel = "launch.cancel",
    LaunchRestart = "launch.restart",
    LaunchPrune = "launch.prune",
    LaunchDelete = "launch.delete",
    LaunchLogs = "launch.logs",
    UsageSubscriptionGet = "usage.subscription.get",
    AccessPresenceReport = "access.presence.report",
});

string_enum!(RequestDataExpectResponse {
    Single = "single",
    Stream = "stream",
    Accepted = "accepted",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct RequestDataExpect {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub response: ::std::option::Option<RequestDataExpectResponse>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub events: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct RequestData {
    pub method: RequestDataMethod,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub params: ::std::option::Option<::serde_json::Value>,
    #[contract(int, range(gt = 0), safe)]
    #[serde(
        rename = "timeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub timeout_ms: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub expect: ::std::option::Option<RequestDataExpect>,
}

string_enum!(ResponseDataMethod {
    AgentConfigurationGet = "agentConfiguration.get",
    AgentConfigurationSave = "agentConfiguration.save",
    AgentConfigurationGetEffective = "agentConfiguration.getEffective",
    AgentConfigurationResolveProject = "agentConfiguration.resolveProject",
    ConversationDefaultsGet = "conversationDefaults.get",
    ConversationDefaultsSave = "conversationDefaults.save",
    ConversationPreviewAgentProfile = "conversation.previewAgentProfile",
    ToolCallGetDetails = "toolCall.getDetails",
    ProjectCreate = "project.create",
    ProjectList = "project.list",
    ProjectGet = "project.get",
    ProjectUpdate = "project.update",
    ProjectDelete = "project.delete",
    ConversationCreate = "conversation.create",
    ConversationList = "conversation.list",
    ConversationGetSnapshot = "conversation.getSnapshot",
    ConversationGetUsage = "conversation.getUsage",
    ConversationPreviewSystemPrompt = "conversation.previewSystemPrompt",
    ConversationGetHistory = "conversation.getHistory",
    ConversationGetTree = "conversation.getTree",
    ConversationGetEventsSince = "conversation.getEventsSince",
    ConversationSetAgentProfile = "conversation.setAgentProfile",
    ConversationConfigure = "conversation.configure",
    ConversationUpdate = "conversation.update",
    ConversationSelectHead = "conversation.selectHead",
    ConversationFork = "conversation.fork",
    ConversationCompact = "conversation.compact",
    ConversationCancelCompaction = "conversation.cancelCompaction",
    ConversationDelete = "conversation.delete",
    ConversationPause = "conversation.pause",
    ConversationResume = "conversation.resume",
    ConversationRetryResponse = "conversation.retryResponse",
    ConversationStop = "conversation.stop",
    ConversationForcePush = "conversation.forcePush",
    ConversationContinue = "conversation.continue",
    InputSubmit = "input.submit",
    InputCancel = "input.cancel",
    InteractionResolve = "interaction.resolve",
    AsyncBashLogs = "asyncBash.logs",
    AsyncBashCancel = "asyncBash.cancel",
    ModelList = "model.list",
    PermissionRuleSetList = "permissionRuleSet.list",
    PermissionConfigurationGet = "permission.configuration.get",
    PermissionRuleSave = "permission.rule.save",
    PermissionRuleDelete = "permission.rule.delete",
    SkillList = "skill.list",
    ConfigurationAttention = "configuration.attention",
    ConfigurationReview = "configuration.review",
    ConfigurationDecide = "configuration.decide",
    SkillReview = "skill.review",
    ToolList = "tool.list",
    ProjectConfigurationHealth = "project.configuration.health",
    ProjectConfigurationResolve = "project.configuration.resolve",
    ProjectOpenEditor = "project.openEditor",
    ProjectOpenTerminal = "project.openTerminal",
    PromptSuggestionListForProject = "promptSuggestion.listForProject",
    PromptSuggestionStatusesList = "promptSuggestion.statuses.list",
    PromptSuggestionProjectFileTrust = "promptSuggestion.projectFile.trust",
    PromptSuggestionEnabledUpdate = "promptSuggestion.enabled.update",
    PromptSuggestionCreate = "promptSuggestion.create",
    PromptTemplateList = "promptTemplate.list",
    PromptTemplateSave = "promptTemplate.save",
    PromptTemplateDelete = "promptTemplate.delete",
    AgentConfigurationReload = "agentConfiguration.reload",
    AgentProfilesList = "agentProfiles.list",
    AgentProfilesRead = "agentProfiles.read",
    AgentProfilesSave = "agentProfiles.save",
    AgentProfilesDelete = "agentProfiles.delete",
    AgentProfilesReset = "agentProfiles.reset",
    AgentConfigurationRepairPreview = "agentConfiguration.repairPreview",
    AgentConfigurationRepairApply = "agentConfiguration.repairApply",
    ExtensionsGet = "extensions.get",
    ExtensionsSave = "extensions.save",
    ExtensionsReset = "extensions.reset",
    ExtensionsTrustProject = "extensions.trustProject",
    ExtensionsReload = "extensions.reload",
    ExtensionsPanelsEvent = "extensions.panels.event",
    ExtensionsPanelsGet = "extensions.panels.get",
    ExtensionsPanelsList = "extensions.panels.list",
    ExtensionsPanelsRestart = "extensions.panels.restart",
    ExtensionsUiContributions = "extensions.ui.contributions",
    ExtensionsUiThemes = "extensions.ui.themes",
    ExtensionsUiFileInfo = "extensions.ui.file.info",
    ExtensionsUiFileRead = "extensions.ui.file.read",
    ExtensionsUiFileWrite = "extensions.ui.file.write",
    ExtensionsUiSettingsGet = "extensions.ui.settings.get",
    ExtensionsUiProjectInfo = "extensions.ui.project.info",
    ExtensionsUiBackendCall = "extensions.ui.backend.call",
    ExtensionsUiChatStartConversation = "extensions.ui.chat.startConversation",
    ExtensionsUiStoreGet = "extensions.ui.store.get",
    ExtensionsUiStoreSet = "extensions.ui.store.set",
    ExtensionsUiStoreDelete = "extensions.ui.store.delete",
    ExtensionsUiStoreKeys = "extensions.ui.store.keys",
    ExtensionsUiReportFrameError = "extensions.ui.reportFrameError",
    McpServersList = "mcp.servers.list",
    McpServersSave = "mcp.servers.save",
    McpServersRemove = "mcp.servers.remove",
    McpServersTest = "mcp.servers.test",
    McpServersDisconnect = "mcp.servers.disconnect",
    McpServersReview = "mcp.servers.review",
    MaintenanceGet = "maintenance.get",
    MaintenanceCancel = "maintenance.cancel",
    ActivityDeleteConversation = "activity.deleteConversation",
    ActivityList = "activity.list",
    ActivityCancel = "activity.cancel",
    ActivityRetry = "activity.retry",
    ActivityDismiss = "activity.dismiss",
    ActivityClear = "activity.clear",
    BackgroundJobsList = "backgroundJobs.list",
    BackgroundJobsRunNow = "backgroundJobs.runNow",
    PacksList = "packs.list",
    PacksInstall = "packs.install",
    PacksCancel = "packs.cancel",
    PacksRemove = "packs.remove",
    SpeechStatus = "speech.status",
    SpeechUnload = "speech.unload",
    TranscriptionStatus = "transcription.status",
    TranscriptionUnload = "transcription.unload",
    AuthProvidersList = "auth.providers.list",
    AccountsList = "accounts.list",
    AccountsSave = "accounts.save",
    AccountsDelete = "accounts.delete",
    AccountsMove = "accounts.move",
    AccountsDuplicate = "accounts.duplicate",
    AccountsClearCredentials = "accounts.clearCredentials",
    AccountsSignIn = "accounts.signIn",
    AccountsHealthList = "accounts.health.list",
    AccountsTest = "accounts.test",
    CompletionSearch = "completion.search",
    CompletionSelect = "completion.select",
    FilesystemLocationsGet = "filesystem.locations.get",
    FilesystemDirectoriesCreate = "filesystem.directories.create",
    FilesystemDirectoriesList = "filesystem.directories.list",
    FilesystemProjectEntriesList = "filesystem.project.entries.list",
    FilesystemProjectMonitorSync = "filesystem.project.monitor.sync",
    FilesystemProjectMonitorClear = "filesystem.project.monitor.clear",
    FilesystemProjectRefresh = "filesystem.project.refresh",
    FilesystemProjectEntriesCreate = "filesystem.project.entries.create",
    FilesystemProjectEntriesMove = "filesystem.project.entries.move",
    FilesystemProjectEntriesCopy = "filesystem.project.entries.copy",
    FilesystemProjectEntriesDelete = "filesystem.project.entries.delete",
    FilesystemProjectEntriesTrash = "filesystem.project.entries.trash",
    FilesystemProjectPathsSearch = "filesystem.project.paths.search",
    FilesystemProjectContentSearch = "filesystem.project.content.search",
    FilesystemProjectEntriesSearch = "filesystem.project.entries.search",
    GitOperationCancel = "git.operation.cancel",
    GitOperationStart = "git.operation.start",
    GitOperationBulkStart = "git.operation.bulk.start",
    GithubIssueGet = "github.issue.get",
    GithubIssueRefresh = "github.issue.refresh",
    GithubIssueSearch = "github.issue.search",
    GithubIssueSnapshotGet = "github.issue.snapshot.get",
    GithubIssueWatchClear = "github.issue.watch.clear",
    GithubIssueWatchSync = "github.issue.watch.sync",
    GithubPrCachedList = "github.pr.cached.list",
    GitWorkspaceWatchSync = "git.workspace.watch.sync",
    GitWorkspaceWatchClear = "git.workspace.watch.clear",
    GitWorkspaceSnapshotGet = "git.workspace.snapshot.get",
    GitRepoDetailGet = "git.repo.detail.get",
    GitWorkspaceRefresh = "git.workspace.refresh",
    GitProjectFilesStatusGet = "git.project.files.status.get",
    GitBranchesList = "git.branches.list",
    GitBranchCreate = "git.branch.create",
    GitBranchSwitch = "git.branch.switch",
    GitBranchDelete = "git.branch.delete",
    GitWorktreeCreate = "git.worktree.create",
    GitWorktreeRemove = "git.worktree.remove",
    GitFileDiffGet = "git.file.diff.get",
    GitFileStage = "git.file.stage",
    GitFileUnstage = "git.file.unstage",
    GitFileDiscard = "git.file.discard",
    GitStashCreate = "git.stash.create",
    GitStashApply = "git.stash.apply",
    GitStashDrop = "git.stash.drop",
    GithubStatusGet = "github.status.get",
    GithubPrSnapshotGet = "github.pr.snapshot.get",
    GithubPrWatchSync = "github.pr.watch.sync",
    GithubPrWatchClear = "github.pr.watch.clear",
    GithubPrRefresh = "github.pr.refresh",
    GithubPrExpect = "github.pr.expect",
    GithubPrList = "github.pr.list",
    GithubPrInitialGet = "github.pr.initial.get",
    GithubPrCoreGet = "github.pr.core.get",
    GithubPrConversationGet = "github.pr.conversation.get",
    GithubPrOverviewGet = "github.pr.overview.get",
    GithubPrCommitsGet = "github.pr.commits.get",
    GithubPrChecksGet = "github.pr.checks.get",
    GithubPrFilesGet = "github.pr.files.get",
    GithubPrFileDiffGet = "github.pr.file.diff.get",
    GithubPrMerge = "github.pr.merge",
    ProviderCatalogGet = "providerCatalog.get",
    ProviderCatalogCustomUpsert = "providerCatalog.custom.upsert",
    ProviderCatalogCustomDelete = "providerCatalog.custom.delete",
    ProviderCatalogModelUpsert = "providerCatalog.model.upsert",
    ProviderCatalogModelDelete = "providerCatalog.model.delete",
    ScratchNoteList = "scratchNote.list",
    ScratchNoteCreate = "scratchNote.create",
    ScratchNoteUpdate = "scratchNote.update",
    ScratchNoteDelete = "scratchNote.delete",
    ConversationTitlesTest = "conversationTitles.test",
    SettingsGet = "settings.get",
    SettingsUpdate = "settings.update",
    ApplicationConfigurationGet = "applicationConfiguration.get",
    ApplicationConfigurationUpdate = "applicationConfiguration.update",
    StatusLatestReleaseGet = "status.latestRelease.get",
    StorageInfo = "storage.info",
    StorageUsageGet = "storage.usage.get",
    StorageCleanup = "storage.cleanup",
    LaunchDefinitionList = "launchDefinition.list",
    LaunchDefinitionCreate = "launchDefinition.create",
    LaunchDefinitionUpdate = "launchDefinition.update",
    LaunchDefinitionDelete = "launchDefinition.delete",
    LaunchFolderCreate = "launchFolder.create",
    LaunchFolderRename = "launchFolder.rename",
    LaunchFolderDelete = "launchFolder.delete",
    LaunchCatalogMove = "launchCatalog.move",
    LaunchList = "launch.list",
    LaunchStart = "launch.start",
    LaunchStartDefinition = "launch.startDefinition",
    LaunchGet = "launch.get",
    LaunchCancel = "launch.cancel",
    LaunchRestart = "launch.restart",
    LaunchPrune = "launch.prune",
    LaunchDelete = "launch.delete",
    LaunchLogs = "launch.logs",
    UsageSubscriptionGet = "usage.subscription.get",
    AccessPresenceReport = "access.presence.report",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StreamCursor {
    #[contract(len(min = 1))]
    pub stream: ::std::string::String,
    #[contract(int, range(min = 0), safe)]
    #[serde(rename = "processedSeq")]
    pub processed_seq: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ResponseDataCursor {
    pub streams: ::std::vec::Vec<StreamCursor>,
}

string_enum!(EventBatchReason {
    Replay = "replay",
    Live = "live",
    SnapshotDelta = "snapshot_delta",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "wire::event_batch")]
pub struct EventBatchData {
    #[contract(len(min = 1))]
    pub stream: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "batchId")]
    pub batch_id: ::std::string::String,
    pub reason: EventBatchReason,
    pub events: ::std::vec::Vec<EventEnvelope>,
    #[contract(int, range(gt = 0), safe)]
    #[serde(rename = "firstSeq")]
    pub first_seq: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0), safe)]
    #[serde(rename = "lastSeq")]
    pub last_seq: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ResponseData {
    pub ok: crate::lit::True,
    pub method: ResponseDataMethod,
    #[serde(serialize_with = "crate::num::js")]
    pub result: ::serde_json::Value,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cursor: ::std::option::Option<ResponseDataCursor>,
    #[serde(
        rename = "eventBatches",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub event_batches: ::std::option::Option<::std::vec::Vec<EventBatchData>>,
}

string_enum!(NerveErrorCode {
    InvalidJson = "INVALID_JSON",
    InvalidMessage = "INVALID_MESSAGE",
    UnknownMessageKind = "UNKNOWN_MESSAGE_KIND",
    ProtocolVersionUnsupported = "PROTOCOL_VERSION_UNSUPPORTED",
    CapabilityRequired = "CAPABILITY_REQUIRED",
    CapabilityNotNegotiated = "CAPABILITY_NOT_NEGOTIATED",
    MessageTooLarge = "MESSAGE_TOO_LARGE",
    RateLimited = "RATE_LIMITED",
    SessionRejected = "SESSION_REJECTED",
    SessionRequired = "SESSION_REQUIRED",
    SessionExpired = "SESSION_EXPIRED",
    SessionNotFound = "SESSION_NOT_FOUND",
    TransportUnavailable = "TRANSPORT_UNAVAILABLE",
    HeartbeatTimeout = "HEARTBEAT_TIMEOUT",
    ServerShuttingDown = "SERVER_SHUTTING_DOWN",
    ServerBusy = "SERVER_BUSY",
    AuthRequired = "AUTH_REQUIRED",
    AuthInvalid = "AUTH_INVALID",
    AuthExpired = "AUTH_EXPIRED",
    AuthForbidden = "AUTH_FORBIDDEN",
    OriginForbidden = "ORIGIN_FORBIDDEN",
    PolicyDenied = "POLICY_DENIED",
    ReplayUnavailable = "REPLAY_UNAVAILABLE",
    CursorTooOld = "CURSOR_TOO_OLD",
    CursorAheadOfServer = "CURSOR_AHEAD_OF_SERVER",
    StreamNotFound = "STREAM_NOT_FOUND",
    EventGapDetected = "EVENT_GAP_DETECTED",
    AckInvalid = "ACK_INVALID",
    ResyncRequired = "RESYNC_REQUIRED",
    MethodNotFound = "METHOD_NOT_FOUND",
    ValidationFailed = "VALIDATION_FAILED",
    DomainValidationFailed = "DOMAIN_VALIDATION_FAILED",
    ResourceNotFound = "RESOURCE_NOT_FOUND",
    Conflict = "CONFLICT",
    OperationCancelled = "OPERATION_CANCELLED",
    OperationTimeout = "OPERATION_TIMEOUT",
    InternalError = "INTERNAL_ERROR",
    ServiceUnavailable = "SERVICE_UNAVAILABLE",
    Booting = "BOOTING",
});

string_enum!(ErrorDataRecoveryAction {
    None = "none",
    Retry = "retry",
    Reconnect = "reconnect",
    Reload = "reload",
    LoadSnapshot = "load_snapshot",
    Reauthenticate = "reauthenticate",
    ContactSupport = "contact_support",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ErrorDataRecovery {
    pub action: ErrorDataRecoveryAction,
    #[contract(int, range(min = 0), safe)]
    #[serde(
        rename = "retryAfterMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub retry_after_ms: ::std::option::Option<u64>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub method: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ErrorData {
    pub code: NerveErrorCode,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub close: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub details:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub recovery: ::std::option::Option<ErrorDataRecovery>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct EventNotifyData {
    #[contract(items(min = 1))]
    pub events: ::std::vec::Vec<NotifyEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SubscriptionSetData {
    #[contract(len(min = 1))]
    #[serde(rename = "sessionId")]
    pub session_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "subscriptionId")]
    pub subscription_id: ::std::string::String,
    #[contract(check = "wire::unique_streams")]
    pub streams: ::std::vec::Vec<StreamCursor>,
}

string_enum!(StreamSubscriptionMode {
    Live = "live",
    Replay = "replay",
    SnapshotRequired = "snapshot_required",
    Unavailable = "unavailable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SubscribedStreamState {
    #[contract(len(min = 1))]
    pub stream: ::std::string::String,
    #[contract(int, range(min = 0), safe)]
    #[serde(rename = "latestSeq")]
    pub latest_seq: u64,
    #[contract(int, range(min = 0), safe)]
    #[serde(rename = "earliestAvailableSeq")]
    pub earliest_available_seq: u64,
    pub mode: StreamSubscriptionMode,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SubscriptionUpdatedData {
    #[contract(len(min = 1))]
    #[serde(rename = "sessionId")]
    pub session_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "subscriptionId")]
    pub subscription_id: ::std::string::String,
    pub accepted: bool,
    #[contract(check = "wire::unique_streams")]
    pub streams: ::std::vec::Vec<SubscribedStreamState>,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

string_enum!(ProtocolErrorMessageProtocol {
    Nerve = "nerve",
});

string_enum!(ProtocolErrorMessageKind {
    Error = "error",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolErrorMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolErrorMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolErrorMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolErrorMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProtocolErrorMessage {
    pub protocol: ProtocolErrorMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: ProtocolErrorMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta:
        ::std::option::Option<crate::Record<::std::option::Option<ProtocolErrorMessageMetaValue>>>,
    pub data: ErrorData,
}

string_enum!(EventBatchMessageProtocol {
    Nerve = "nerve",
});

string_enum!(EventBatchMessageKind {
    EventBatch = "event.batch",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum EventBatchMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for EventBatchMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for EventBatchMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for EventBatchMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct EventBatchMessage {
    pub protocol: EventBatchMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: EventBatchMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta:
        ::std::option::Option<crate::Record<::std::option::Option<EventBatchMessageMetaValue>>>,
    pub data: EventBatchData,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SnapshotCursor {
    pub streams: ::std::vec::Vec<StreamCursor>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StreamState {
    #[contract(len(min = 1))]
    pub stream: ::std::string::String,
    #[contract(int, range(min = 0), safe)]
    #[serde(rename = "latestSeq")]
    pub latest_seq: u64,
    #[contract(int, range(min = 0), safe)]
    #[serde(rename = "earliestAvailableSeq")]
    pub earliest_available_seq: u64,
}

string_enum!(ProtocolV1MessageHelloProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageHelloMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageHelloMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageHelloMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageHelloMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageWelcomeProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageWelcomeMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageWelcomeMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageWelcomeMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageWelcomeMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageReadyProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageReadyMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageReadyMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageReadyMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageReadyMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageHeartbeatProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageHeartbeatMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageHeartbeatMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageHeartbeatMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageHeartbeatMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageGoodbyeProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageGoodbyeMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageGoodbyeMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageGoodbyeMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageGoodbyeMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageRequestProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageRequestMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageRequestMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageRequestMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageRequestMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageResponseProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageResponseMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageResponseMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageResponseMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageResponseMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageErrorProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageErrorMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageErrorMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageErrorMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageErrorMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageEventBatchProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageEventBatchMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageEventBatchMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageEventBatchMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageEventBatchMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageEventNotifyProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageEventNotifyMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolV1MessageEventNotifyMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageEventNotifyMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageEventNotifyMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageStreamSubscriptionSetProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageStreamSubscriptionSetMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String>
    for ProtocolV1MessageStreamSubscriptionSetMetaValue
{
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageStreamSubscriptionSetMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageStreamSubscriptionSetMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(ProtocolV1MessageStreamSubscriptionUpdatedProtocol {
    Nerve = "nerve",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolV1MessageStreamSubscriptionUpdatedMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String>
    for ProtocolV1MessageStreamSubscriptionUpdatedMetaValue
{
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolV1MessageStreamSubscriptionUpdatedMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolV1MessageStreamSubscriptionUpdatedMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum ProtocolV1Message {
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "hello")]
    Hello {
        protocol: ProtocolV1MessageHelloProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageHelloMetaValue>>,
        >,
        data: HelloData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "welcome")]
    Welcome {
        protocol: ProtocolV1MessageWelcomeProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageWelcomeMetaValue>>,
        >,
        data: WelcomeData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "ready")]
    Ready {
        protocol: ProtocolV1MessageReadyProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageReadyMetaValue>>,
        >,
        data: ReadyData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "heartbeat")]
    Heartbeat {
        protocol: ProtocolV1MessageHeartbeatProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageHeartbeatMetaValue>>,
        >,
        data: HeartbeatData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "goodbye")]
    Goodbye {
        protocol: ProtocolV1MessageGoodbyeProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageGoodbyeMetaValue>>,
        >,
        data: GoodbyeData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "request")]
    Request {
        protocol: ProtocolV1MessageRequestProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageRequestMetaValue>>,
        >,
        data: RequestData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "response")]
    Response {
        protocol: ProtocolV1MessageResponseProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageResponseMetaValue>>,
        >,
        data: ResponseData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "error")]
    Error {
        protocol: ProtocolV1MessageErrorProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageErrorMetaValue>>,
        >,
        data: ErrorData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "event.batch")]
    EventBatch {
        protocol: ProtocolV1MessageEventBatchProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageEventBatchMetaValue>>,
        >,
        data: EventBatchData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "event.notify")]
    EventNotify {
        protocol: ProtocolV1MessageEventNotifyProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageEventNotifyMetaValue>>,
        >,
        data: EventNotifyData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "stream.subscription.set")]
    StreamSubscriptionSet {
        protocol: ProtocolV1MessageStreamSubscriptionSetProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<::std::option::Option<ProtocolV1MessageStreamSubscriptionSetMetaValue>>,
        >,
        data: SubscriptionSetData,
    },
    #[contract(strict)]
    #[contract(tag_at = 3)]
    #[serde(rename = "stream.subscription.updated")]
    StreamSubscriptionUpdated {
        protocol: ProtocolV1MessageStreamSubscriptionUpdatedProtocol,
        version: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 256))]
        id: ::std::string::String,
        #[contract(datetime)]
        ts: ::std::string::String,
        source: PeerDescriptor,
        target: PeerDescriptor,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "correlationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        correlation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "causationId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        causation_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "traceId",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        trace_id: ::std::option::Option<::std::string::String>,
        #[contract(len(min = 1, max = 256))]
        #[serde(
            rename = "replyTo",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        reply_to: ::std::option::Option<::std::string::String>,
        #[contract(check = "wire::metadata")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        meta: ::std::option::Option<
            crate::Record<
                ::std::option::Option<ProtocolV1MessageStreamSubscriptionUpdatedMetaValue>,
            >,
        >,
        data: SubscriptionUpdatedData,
    },
}

string_enum!(EventNotifyMessageProtocol {
    Nerve = "nerve",
});

string_enum!(EventNotifyMessageKind {
    EventNotify = "event.notify",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum EventNotifyMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for EventNotifyMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for EventNotifyMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for EventNotifyMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct EventNotifyMessage {
    pub protocol: EventNotifyMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: EventNotifyMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta:
        ::std::option::Option<crate::Record<::std::option::Option<EventNotifyMessageMetaValue>>>,
    pub data: EventNotifyData,
}

string_enum!(ProtocolRequestMessageProtocol {
    Nerve = "nerve",
});

string_enum!(ProtocolRequestMessageKind {
    Request = "request",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolRequestMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolRequestMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolRequestMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolRequestMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProtocolRequestMessage {
    pub protocol: ProtocolRequestMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: ProtocolRequestMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<
        crate::Record<::std::option::Option<ProtocolRequestMessageMetaValue>>,
    >,
    pub data: RequestData,
}

string_enum!(ProtocolResponseMessageProtocol {
    Nerve = "nerve",
});

string_enum!(ProtocolResponseMessageKind {
    Response = "response",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ProtocolResponseMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ProtocolResponseMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ProtocolResponseMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ProtocolResponseMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProtocolResponseMessage {
    pub protocol: ProtocolResponseMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: ProtocolResponseMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<
        crate::Record<::std::option::Option<ProtocolResponseMessageMetaValue>>,
    >,
    pub data: ResponseData,
}

string_enum!(GoodbyeMessageProtocol {
    Nerve = "nerve",
});

string_enum!(GoodbyeMessageKind {
    Goodbye = "goodbye",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum GoodbyeMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for GoodbyeMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for GoodbyeMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for GoodbyeMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct GoodbyeMessage {
    pub protocol: GoodbyeMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: GoodbyeMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<crate::Record<::std::option::Option<GoodbyeMessageMetaValue>>>,
    pub data: GoodbyeData,
}

string_enum!(HeartbeatMessageProtocol {
    Nerve = "nerve",
});

string_enum!(HeartbeatMessageKind {
    Heartbeat = "heartbeat",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum HeartbeatMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for HeartbeatMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for HeartbeatMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for HeartbeatMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HeartbeatMessage {
    pub protocol: HeartbeatMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: HeartbeatMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta:
        ::std::option::Option<crate::Record<::std::option::Option<HeartbeatMessageMetaValue>>>,
    pub data: HeartbeatData,
}

string_enum!(HelloMessageProtocol {
    Nerve = "nerve",
});

string_enum!(HelloMessageKind {
    Hello = "hello",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum HelloMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for HelloMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for HelloMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for HelloMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HelloMessage {
    pub protocol: HelloMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: HelloMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<crate::Record<::std::option::Option<HelloMessageMetaValue>>>,
    pub data: HelloData,
}

string_enum!(ReadyMessageProtocol {
    Nerve = "nerve",
});

string_enum!(ReadyMessageKind {
    Ready = "ready",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ReadyMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ReadyMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ReadyMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ReadyMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ReadyMessage {
    pub protocol: ReadyMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: ReadyMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<crate::Record<::std::option::Option<ReadyMessageMetaValue>>>,
    pub data: ReadyData,
}

string_enum!(WelcomeMessageProtocol {
    Nerve = "nerve",
});

string_enum!(WelcomeMessageKind {
    Welcome = "welcome",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum WelcomeMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for WelcomeMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for WelcomeMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for WelcomeMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct WelcomeMessage {
    pub protocol: WelcomeMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: WelcomeMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<crate::Record<::std::option::Option<WelcomeMessageMetaValue>>>,
    pub data: WelcomeData,
}

string_enum!(StreamSubscriptionSetMessageProtocol {
    Nerve = "nerve",
});

string_enum!(StreamSubscriptionSetMessageKind {
    StreamSubscriptionSet = "stream.subscription.set",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum StreamSubscriptionSetMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for StreamSubscriptionSetMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for StreamSubscriptionSetMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for StreamSubscriptionSetMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct StreamSubscriptionSetMessage {
    pub protocol: StreamSubscriptionSetMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: StreamSubscriptionSetMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<
        crate::Record<::std::option::Option<StreamSubscriptionSetMessageMetaValue>>,
    >,
    pub data: SubscriptionSetData,
}

string_enum!(StreamSubscriptionUpdatedMessageProtocol {
    Nerve = "nerve",
});

string_enum!(StreamSubscriptionUpdatedMessageKind {
    StreamSubscriptionUpdated = "stream.subscription.updated",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum StreamSubscriptionUpdatedMessageMetaValue {
    Variant0(#[contract(len(max = 1024))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for StreamSubscriptionUpdatedMessageMetaValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for StreamSubscriptionUpdatedMessageMetaValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for StreamSubscriptionUpdatedMessageMetaValue {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct StreamSubscriptionUpdatedMessage {
    pub protocol: StreamSubscriptionUpdatedMessageProtocol,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    pub kind: StreamSubscriptionUpdatedMessageKind,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: PeerDescriptor,
    pub target: PeerDescriptor,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "correlationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub correlation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "causationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub causation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "traceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trace_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "replyTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reply_to: ::std::option::Option<::std::string::String>,
    #[contract(check = "wire::metadata")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<
        crate::Record<::std::option::Option<StreamSubscriptionUpdatedMessageMetaValue>>,
    >,
    pub data: SubscriptionUpdatedData,
}

pub type PeerDescriptorRole = PeerRole;
