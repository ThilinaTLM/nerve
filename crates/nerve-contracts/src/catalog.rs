// The operation catalog of Protocol v1.
operations! {
    AccessPresenceReport = "access.presence.report", Mutation, Session, false, false, AccessPresenceReportParams, AccessPresenceReportResult;
    AccountsClearCredentials = "accounts.clearCredentials", Mutation, Stateless, false, false, AccountsClearCredentialsParams, AccountsClearCredentialsResult;
    AccountsDelete = "accounts.delete", Mutation, Stateless, false, false, AccountsDeleteParams, AccountsDeleteResult;
    AccountsDuplicate = "accounts.duplicate", Mutation, Stateless, false, false, AccountsDuplicateParams, AccountsDuplicateResult;
    AccountsHealthList = "accounts.health.list", Read, Stateless, false, true, AccountsHealthListParams, AccountsHealthListResult;
    AccountsList = "accounts.list", Read, Stateless, false, true, AccountsListParams, AccountsListResult;
    AccountsMove = "accounts.move", Mutation, Stateless, false, false, AccountsMoveParams, AccountsMoveResult;
    AccountsSave = "accounts.save", Mutation, Stateless, false, false, AccountsSaveParams, AccountsSaveResult;
    AccountsSignIn = "accounts.signIn", Mutation, Stateless, false, false, AccountsSignInParams, AccountsSignInResult;
    AccountsTest = "accounts.test", Mutation, Stateless, false, false, AccountsTestParams, AccountsTestResult;
    ActivityCancel = "activity.cancel", Mutation, Stateless, false, false, ActivityCancelParams, ActivityCancelResult;
    ActivityClear = "activity.clear", Mutation, Stateless, false, true, ActivityClearParams, ActivityClearResult;
    ActivityDeleteConversation = "activity.deleteConversation", Mutation, Stateless, false, false, ActivityDeleteConversationParams, ActivityDeleteConversationResult;
    ActivityDismiss = "activity.dismiss", Mutation, Stateless, false, false, ActivityDismissParams, ActivityDismissResult;
    ActivityList = "activity.list", Read, Stateless, false, true, ActivityListParams, ActivityListResult;
    ActivityRetry = "activity.retry", Mutation, Stateless, false, false, ActivityRetryParams, ActivityRetryResult;
    AgentConfigurationGet = "agentConfiguration.get", Read, Stateless, false, false, AgentConfigurationGetParams, AgentConfigurationGetResult;
    AgentConfigurationGetEffective = "agentConfiguration.getEffective", Read, Stateless, false, false, AgentConfigurationGetEffectiveParams, AgentConfigurationGetEffectiveResult;
    AgentConfigurationReload = "agentConfiguration.reload", Mutation, Stateless, false, false, AgentConfigurationReloadParams, AgentConfigurationReloadResult;
    AgentConfigurationRepairApply = "agentConfiguration.repairApply", Mutation, Stateless, false, false, AgentConfigurationRepairApplyParams, AgentConfigurationRepairApplyResult;
    AgentConfigurationRepairPreview = "agentConfiguration.repairPreview", Read, Stateless, false, false, AgentConfigurationRepairPreviewParams, AgentConfigurationRepairPreviewResult;
    AgentConfigurationResolveProject = "agentConfiguration.resolveProject", Read, Stateless, false, false, AgentConfigurationResolveProjectParams, AgentConfigurationResolveProjectResult;
    AgentConfigurationSave = "agentConfiguration.save", Mutation, Stateless, false, false, AgentConfigurationSaveParams, AgentConfigurationSaveResult;
    AgentProfilesDelete = "agentProfiles.delete", Mutation, Stateless, false, false, AgentProfilesDeleteParams, AgentProfilesDeleteResult;
    AgentProfilesList = "agentProfiles.list", Read, Stateless, false, false, AgentProfilesListParams, AgentProfilesListResult;
    AgentProfilesRead = "agentProfiles.read", Read, Stateless, false, false, AgentProfilesReadParams, AgentProfilesReadResult;
    AgentProfilesReset = "agentProfiles.reset", Mutation, Stateless, false, false, AgentProfilesResetParams, AgentProfilesResetResult;
    AgentProfilesSave = "agentProfiles.save", Mutation, Stateless, false, false, AgentProfilesSaveParams, AgentProfilesSaveResult;
    ApplicationConfigurationGet = "applicationConfiguration.get", Read, Stateless, false, true, ApplicationConfigurationGetParams, ApplicationConfigurationGetResult;
    ApplicationConfigurationUpdate = "applicationConfiguration.update", Mutation, Stateless, false, false, ApplicationConfigurationUpdateParams, ApplicationConfigurationUpdateResult;
    ApplicationLogPrune = "applicationLog.prune", Mutation, Stateless, false, false, ApplicationLogPruneParams, ApplicationLogPruneResult;
    AsyncBashCancel = "asyncBash.cancel", Mutation, Stateless, false, false, AsyncBashCancelParams, AsyncBashCancelResult;
    AsyncBashLogs = "asyncBash.logs", Read, Stateless, false, false, AsyncBashLogsParams, AsyncBashLogsResult;
    AuthProvidersList = "auth.providers.list", Read, Stateless, false, true, AuthProvidersListParams, AuthProvidersListResult;
    BackgroundJobsList = "backgroundJobs.list", Read, Stateless, false, true, BackgroundJobsListParams, BackgroundJobsListResult;
    BackgroundJobsRunNow = "backgroundJobs.runNow", Mutation, Stateless, false, false, BackgroundJobsRunNowParams, BackgroundJobsRunNowResult;
    CompletionSearch = "completion.search", Read, Stateless, false, false, CompletionSearchParams, CompletionSearchResult;
    CompletionSelect = "completion.select", Mutation, Stateless, false, false, CompletionSelectParams, CompletionSelectResult;
    CompletionSlashList = "completion.slash.list", Read, Stateless, false, true, CompletionSlashListParams, CompletionSlashListResult;
    ConfigurationAttention = "configuration.attention", Read, Stateless, false, false, ConfigurationAttentionParams, ConfigurationAttentionResult;
    ConfigurationDecide = "configuration.decide", Mutation, Stateless, false, false, ConfigurationDecideParams, ConfigurationDecideResult;
    ConfigurationReview = "configuration.review", Read, Stateless, false, false, ConfigurationReviewParams, ConfigurationReviewResult;
    ConversationCancelCompaction = "conversation.cancelCompaction", Mutation, Stateless, false, false, ConversationCancelCompactionParams, ConversationCancelCompactionResult;
    ConversationCompact = "conversation.compact", Mutation, Stateless, false, false, ConversationCompactParams, ConversationCompactResult;
    ConversationConfigure = "conversation.configure", Mutation, Stateless, false, false, ConversationConfigureParams, ConversationConfigureResult;
    ConversationContinue = "conversation.continue", Mutation, Stateless, false, false, ConversationContinueParams, ConversationContinueResult;
    ConversationCreate = "conversation.create", Mutation, Stateless, false, false, ConversationCreateParams, ConversationCreateResult;
    ConversationDelete = "conversation.delete", Mutation, Stateless, false, false, ConversationDeleteParams, ConversationDeleteResult;
    ConversationForcePush = "conversation.forcePush", Mutation, Stateless, false, false, ConversationForcePushParams, ConversationForcePushResult;
    ConversationFork = "conversation.fork", Mutation, Stateless, false, false, ConversationForkParams, ConversationForkResult;
    ConversationGetEventsSince = "conversation.getEventsSince", Read, Stateless, true, false, ConversationGetEventsSinceParams, ConversationGetEventsSinceResult;
    ConversationGetHistory = "conversation.getHistory", Read, Stateless, true, false, ConversationGetHistoryParams, ConversationGetHistoryResult;
    ConversationGetSnapshot = "conversation.getSnapshot", Read, Stateless, false, false, ConversationGetSnapshotParams, ConversationGetSnapshotResult;
    ConversationGetTree = "conversation.getTree", Read, Stateless, false, false, ConversationGetTreeParams, ConversationGetTreeResult;
    ConversationGetUsage = "conversation.getUsage", Read, Stateless, false, false, ConversationGetUsageParams, ConversationGetUsageResult;
    ConversationList = "conversation.list", Read, Stateless, false, false, ConversationListParams, ConversationListResult;
    ConversationPause = "conversation.pause", Mutation, Stateless, false, false, ConversationPauseParams, ConversationPauseResult;
    ConversationPreviewAgentProfile = "conversation.previewAgentProfile", Read, Stateless, false, false, ConversationPreviewAgentProfileParams, ConversationPreviewAgentProfileResult;
    ConversationPreviewSystemPrompt = "conversation.previewSystemPrompt", Read, Stateless, false, false, ConversationPreviewSystemPromptParams, ConversationPreviewSystemPromptResult;
    ConversationResume = "conversation.resume", Mutation, Stateless, false, false, ConversationResumeParams, ConversationResumeResult;
    ConversationRetryResponse = "conversation.retryResponse", Mutation, Stateless, false, false, ConversationRetryResponseParams, ConversationRetryResponseResult;
    ConversationSelectHead = "conversation.selectHead", Mutation, Stateless, false, false, ConversationSelectHeadParams, ConversationSelectHeadResult;
    ConversationSetAgentProfile = "conversation.setAgentProfile", Mutation, Stateless, false, false, ConversationSetAgentProfileParams, ConversationSetAgentProfileResult;
    ConversationStop = "conversation.stop", Mutation, Stateless, false, false, ConversationStopParams, ConversationStopResult;
    ConversationUpdate = "conversation.update", Mutation, Stateless, false, false, ConversationUpdateParams, ConversationUpdateResult;
    ConversationDefaultsGet = "conversationDefaults.get", Read, Stateless, false, false, ConversationDefaultsGetParams, ConversationDefaultsGetResult;
    ConversationDefaultsSave = "conversationDefaults.save", Mutation, Stateless, false, false, ConversationDefaultsSaveParams, ConversationDefaultsSaveResult;
    ConversationTitlesTest = "conversationTitles.test", Mutation, Stateless, false, true, ConversationTitlesTestParams, ConversationTitlesTestResult;
    ExtensionsGet = "extensions.get", Read, Stateless, false, false, ExtensionsGetParams, ExtensionsGetResult;
    ExtensionsReload = "extensions.reload", Mutation, Stateless, false, false, ExtensionsReloadParams, ExtensionsReloadResult;
    ExtensionsReset = "extensions.reset", Mutation, Stateless, false, false, ExtensionsResetParams, ExtensionsResetResult;
    ExtensionsSave = "extensions.save", Mutation, Stateless, false, false, ExtensionsSaveParams, ExtensionsSaveResult;
    ExtensionsTrustProject = "extensions.trustProject", Mutation, Stateless, false, false, ExtensionsTrustProjectParams, ExtensionsTrustProjectResult;
    ExtensionsUiBackendCall = "extensions.ui.backend.call", Mutation, Stateless, false, false, ExtensionsUiBackendCallParams, ExtensionsUiBackendCallResult;
    ExtensionsUiChatStartConversation = "extensions.ui.chat.startConversation", Mutation, Stateless, false, false, ExtensionsUiChatStartConversationParams, ExtensionsUiChatStartConversationResult;
    ExtensionsUiContributions = "extensions.ui.contributions", Read, Stateless, false, false, ExtensionsUiContributionsParams, ExtensionsUiContributionsResult;
    ExtensionsUiFileInfo = "extensions.ui.file.info", Read, Stateless, false, false, ExtensionsUiFileInfoParams, ExtensionsUiFileInfoResult;
    ExtensionsUiFileRead = "extensions.ui.file.read", Read, Stateless, false, false, ExtensionsUiFileReadParams, ExtensionsUiFileReadResult;
    ExtensionsUiFileWrite = "extensions.ui.file.write", Mutation, Stateless, false, false, ExtensionsUiFileWriteParams, ExtensionsUiFileWriteResult;
    ExtensionsUiProjectInfo = "extensions.ui.project.info", Read, Stateless, false, false, ExtensionsUiProjectInfoParams, ExtensionsUiProjectInfoResult;
    ExtensionsUiReportFrameError = "extensions.ui.reportFrameError", Mutation, Stateless, false, false, ExtensionsUiReportFrameErrorParams, ExtensionsUiReportFrameErrorResult;
    ExtensionsUiSettingsGet = "extensions.ui.settings.get", Read, Stateless, false, false, ExtensionsUiSettingsGetParams, ExtensionsUiSettingsGetResult;
    ExtensionsUiStoreDelete = "extensions.ui.store.delete", Mutation, Stateless, false, false, ExtensionsUiStoreDeleteParams, ExtensionsUiStoreDeleteResult;
    ExtensionsUiStoreGet = "extensions.ui.store.get", Read, Stateless, false, false, ExtensionsUiStoreGetParams, ExtensionsUiStoreGetResult;
    ExtensionsUiStoreKeys = "extensions.ui.store.keys", Read, Stateless, false, false, ExtensionsUiStoreKeysParams, ExtensionsUiStoreKeysResult;
    ExtensionsUiStoreSet = "extensions.ui.store.set", Mutation, Stateless, false, false, ExtensionsUiStoreSetParams, ExtensionsUiStoreSetResult;
    ExtensionsUiThemes = "extensions.ui.themes", Read, Stateless, false, false, ExtensionsUiThemesParams, ExtensionsUiThemesResult;
    FilesystemDirectoriesCreate = "filesystem.directories.create", Mutation, Stateless, false, false, FilesystemDirectoriesCreateParams, FilesystemDirectoriesCreateResult;
    FilesystemDirectoriesList = "filesystem.directories.list", Read, Stateless, false, true, FilesystemDirectoriesListParams, FilesystemDirectoriesListResult;
    FilesystemLocationsGet = "filesystem.locations.get", Read, Stateless, false, false, FilesystemLocationsGetParams, FilesystemLocationsGetResult;
    FilesystemProjectContentSearch = "filesystem.project.content.search", Read, Stateless, false, false, FilesystemProjectContentSearchParams, FilesystemProjectContentSearchResult;
    FilesystemProjectEntriesCopy = "filesystem.project.entries.copy", Mutation, Stateless, false, false, FilesystemProjectEntriesCopyParams, FilesystemProjectEntriesCopyResult;
    FilesystemProjectEntriesCreate = "filesystem.project.entries.create", Mutation, Stateless, false, false, FilesystemProjectEntriesCreateParams, FilesystemProjectEntriesCreateResult;
    FilesystemProjectEntriesDelete = "filesystem.project.entries.delete", Mutation, Stateless, false, false, FilesystemProjectEntriesDeleteParams, FilesystemProjectEntriesDeleteResult;
    FilesystemProjectEntriesList = "filesystem.project.entries.list", Read, Stateless, false, false, FilesystemProjectEntriesListParams, FilesystemProjectEntriesListResult;
    FilesystemProjectEntriesMove = "filesystem.project.entries.move", Mutation, Stateless, false, false, FilesystemProjectEntriesMoveParams, FilesystemProjectEntriesMoveResult;
    FilesystemProjectEntriesTrash = "filesystem.project.entries.trash", Mutation, Stateless, false, false, FilesystemProjectEntriesTrashParams, FilesystemProjectEntriesTrashResult;
    FilesystemProjectMonitorClear = "filesystem.project.monitor.clear", Read, Session, false, false, FilesystemProjectMonitorClearParams, FilesystemProjectMonitorClearResult;
    FilesystemProjectMonitorSync = "filesystem.project.monitor.sync", Read, Session, false, false, FilesystemProjectMonitorSyncParams, FilesystemProjectMonitorSyncResult;
    FilesystemProjectPathsSearch = "filesystem.project.paths.search", Read, Stateless, false, false, FilesystemProjectPathsSearchParams, FilesystemProjectPathsSearchResult;
    FilesystemProjectRefresh = "filesystem.project.refresh", Read, Stateless, false, false, FilesystemProjectRefreshParams, FilesystemProjectRefreshResult;
    GitBranchCreate = "git.branch.create", Mutation, Stateless, false, false, GitBranchCreateParams, GitBranchCreateResult;
    GitBranchDelete = "git.branch.delete", Mutation, Stateless, false, false, GitBranchDeleteParams, GitBranchDeleteResult;
    GitBranchSwitch = "git.branch.switch", Mutation, Stateless, false, false, GitBranchSwitchParams, GitBranchSwitchResult;
    GitBranchesList = "git.branches.list", Read, Stateless, false, false, GitBranchesListParams, GitBranchesListResult;
    GitFileDiffGet = "git.file.diff.get", Read, Stateless, false, false, GitFileDiffGetParams, GitFileDiffGetResult;
    GitFileDiscard = "git.file.discard", Mutation, Stateless, false, false, GitFileDiscardParams, GitFileDiscardResult;
    GitFileStage = "git.file.stage", Mutation, Stateless, false, false, GitFileStageParams, GitFileStageResult;
    GitFileUnstage = "git.file.unstage", Mutation, Stateless, false, false, GitFileUnstageParams, GitFileUnstageResult;
    GitOperationBulkStart = "git.operation.bulk.start", AcceptedAsync, Stateless, false, false, GitOperationBulkStartParams, GitOperationBulkStartResult;
    GitOperationCancel = "git.operation.cancel", Mutation, Stateless, false, false, GitOperationCancelParams, GitOperationCancelResult;
    GitOperationStart = "git.operation.start", AcceptedAsync, Stateless, false, false, GitOperationStartParams, GitOperationStartResult;
    GitProjectFilesStatusGet = "git.project.files.status.get", Read, Stateless, false, false, GitProjectFilesStatusGetParams, GitProjectFilesStatusGetResult;
    GitRepoDetailGet = "git.repo.detail.get", Read, Stateless, false, false, GitRepoDetailGetParams, GitRepoDetailGetResult;
    GitStashApply = "git.stash.apply", Mutation, Stateless, false, false, GitStashApplyParams, GitStashApplyResult;
    GitStashCreate = "git.stash.create", Mutation, Stateless, false, false, GitStashCreateParams, GitStashCreateResult;
    GitStashDrop = "git.stash.drop", Mutation, Stateless, false, false, GitStashDropParams, GitStashDropResult;
    GitWorkspaceRefresh = "git.workspace.refresh", Read, Stateless, false, false, GitWorkspaceRefreshParams, GitWorkspaceRefreshResult;
    GitWorkspaceSnapshotGet = "git.workspace.snapshot.get", Read, Stateless, false, false, GitWorkspaceSnapshotGetParams, GitWorkspaceSnapshotGetResult;
    GitWorkspaceWatchClear = "git.workspace.watch.clear", Read, Session, false, false, GitWorkspaceWatchClearParams, GitWorkspaceWatchClearResult;
    GitWorkspaceWatchSync = "git.workspace.watch.sync", Read, Session, false, false, GitWorkspaceWatchSyncParams, GitWorkspaceWatchSyncResult;
    GitWorktreeCreate = "git.worktree.create", Mutation, Stateless, false, false, GitWorktreeCreateParams, GitWorktreeCreateResult;
    GitWorktreeRemove = "git.worktree.remove", Mutation, Stateless, false, false, GitWorktreeRemoveParams, GitWorktreeRemoveResult;
    GithubIssueList = "github.issue.list", Read, Stateless, false, false, GithubIssueListParams, GithubIssueListResult;
    GithubPrCachedList = "github.pr.cached.list", Read, Stateless, false, false, GithubPrCachedListParams, GithubPrCachedListResult;
    GithubPrChecksGet = "github.pr.checks.get", Read, Stateless, false, false, GithubPrChecksGetParams, GithubPrChecksGetResult;
    GithubPrCommitsGet = "github.pr.commits.get", Read, Stateless, false, false, GithubPrCommitsGetParams, GithubPrCommitsGetResult;
    GithubPrConversationGet = "github.pr.conversation.get", Read, Stateless, false, false, GithubPrConversationGetParams, GithubPrConversationGetResult;
    GithubPrCoreGet = "github.pr.core.get", Read, Stateless, false, false, GithubPrCoreGetParams, GithubPrCoreGetResult;
    GithubPrExpect = "github.pr.expect", Read, Stateless, false, false, GithubPrExpectParams, GithubPrExpectResult;
    GithubPrFileDiffGet = "github.pr.file.diff.get", Read, Stateless, false, false, GithubPrFileDiffGetParams, GithubPrFileDiffGetResult;
    GithubPrFilesGet = "github.pr.files.get", Read, Stateless, false, false, GithubPrFilesGetParams, GithubPrFilesGetResult;
    GithubPrInitialGet = "github.pr.initial.get", Read, Stateless, false, false, GithubPrInitialGetParams, GithubPrInitialGetResult;
    GithubPrList = "github.pr.list", Read, Stateless, false, false, GithubPrListParams, GithubPrListResult;
    GithubPrMerge = "github.pr.merge", Mutation, Stateless, false, false, GithubPrMergeParams, GithubPrMergeResult;
    GithubPrOverviewGet = "github.pr.overview.get", Read, Stateless, false, false, GithubPrOverviewGetParams, GithubPrOverviewGetResult;
    GithubPrRefresh = "github.pr.refresh", Read, Stateless, false, false, GithubPrRefreshParams, GithubPrRefreshResult;
    GithubPrSnapshotGet = "github.pr.snapshot.get", Read, Stateless, false, false, GithubPrSnapshotGetParams, GithubPrSnapshotGetResult;
    GithubPrWatchClear = "github.pr.watch.clear", Read, Session, false, false, GithubPrWatchClearParams, GithubPrWatchClearResult;
    GithubPrWatchSync = "github.pr.watch.sync", Read, Session, false, false, GithubPrWatchSyncParams, GithubPrWatchSyncResult;
    GithubStatusGet = "github.status.get", Read, Stateless, false, false, GithubStatusGetParams, GithubStatusGetResult;
    InputCancel = "input.cancel", Mutation, Stateless, false, false, InputCancelParams, InputCancelResult;
    InputSubmit = "input.submit", Mutation, Stateless, false, false, InputSubmitParams, InputSubmitResult;
    InteractionResolve = "interaction.resolve", Mutation, Stateless, false, false, InteractionResolveParams, InteractionResolveResult;
    LaunchCancel = "launch.cancel", Mutation, Stateless, false, false, LaunchCancelParams, LaunchCancelResult;
    LaunchDelete = "launch.delete", Mutation, Stateless, false, false, LaunchDeleteParams, LaunchDeleteResult;
    LaunchGet = "launch.get", Read, Stateless, false, false, LaunchGetParams, LaunchGetResult;
    LaunchList = "launch.list", Read, Stateless, false, true, LaunchListParams, LaunchListResult;
    LaunchLogs = "launch.logs", Read, Stateless, false, false, LaunchLogsParams, LaunchLogsResult;
    LaunchPrune = "launch.prune", Mutation, Stateless, false, true, LaunchPruneParams, LaunchPruneResult;
    LaunchRestart = "launch.restart", Mutation, Stateless, false, false, LaunchRestartParams, LaunchRestartResult;
    LaunchStart = "launch.start", Mutation, Stateless, false, false, LaunchStartParams, LaunchStartResult;
    LaunchStartDefinition = "launch.startDefinition", Mutation, Stateless, false, false, LaunchStartDefinitionParams, LaunchStartDefinitionResult;
    LaunchCatalogMove = "launchCatalog.move", Mutation, Stateless, false, false, LaunchCatalogMoveParams, LaunchCatalogMoveResult;
    LaunchDefinitionCreate = "launchDefinition.create", Mutation, Stateless, false, false, LaunchDefinitionCreateParams, LaunchDefinitionCreateResult;
    LaunchDefinitionDelete = "launchDefinition.delete", Mutation, Stateless, false, false, LaunchDefinitionDeleteParams, LaunchDefinitionDeleteResult;
    LaunchDefinitionList = "launchDefinition.list", Read, Stateless, false, false, LaunchDefinitionListParams, LaunchDefinitionListResult;
    LaunchDefinitionUpdate = "launchDefinition.update", Mutation, Stateless, false, false, LaunchDefinitionUpdateParams, LaunchDefinitionUpdateResult;
    LaunchFolderCreate = "launchFolder.create", Mutation, Stateless, false, false, LaunchFolderCreateParams, LaunchFolderCreateResult;
    LaunchFolderDelete = "launchFolder.delete", Mutation, Stateless, false, false, LaunchFolderDeleteParams, LaunchFolderDeleteResult;
    LaunchFolderRename = "launchFolder.rename", Mutation, Stateless, false, false, LaunchFolderRenameParams, LaunchFolderRenameResult;
    MaintenanceCancel = "maintenance.cancel", Mutation, Stateless, false, false, MaintenanceCancelParams, MaintenanceCancelResult;
    MaintenanceGet = "maintenance.get", Read, Stateless, false, true, MaintenanceGetParams, MaintenanceGetResult;
    McpServersDisconnect = "mcp.servers.disconnect", Mutation, Stateless, false, false, McpServersDisconnectParams, McpServersDisconnectResult;
    McpServersList = "mcp.servers.list", Read, Stateless, false, false, McpServersListParams, McpServersListResult;
    McpServersRemove = "mcp.servers.remove", Mutation, Stateless, false, false, McpServersRemoveParams, McpServersRemoveResult;
    McpServersReview = "mcp.servers.review", Read, Stateless, false, false, McpServersReviewParams, McpServersReviewResult;
    McpServersSave = "mcp.servers.save", Mutation, Stateless, false, false, McpServersSaveParams, McpServersSaveResult;
    McpServersTest = "mcp.servers.test", Mutation, Stateless, false, false, McpServersTestParams, McpServersTestResult;
    ModelList = "model.list", Read, Stateless, false, true, ModelListParams, ModelListResult;
    PacksCancel = "packs.cancel", Mutation, Stateless, false, false, PacksCancelParams, PacksCancelResult;
    PacksInstall = "packs.install", Mutation, Stateless, false, false, PacksInstallParams, PacksInstallResult;
    PacksList = "packs.list", Read, Stateless, false, true, PacksListParams, PacksListResult;
    PacksRemove = "packs.remove", Mutation, Stateless, false, false, PacksRemoveParams, PacksRemoveResult;
    PermissionConfigurationGet = "permission.configuration.get", Read, Stateless, false, true, PermissionConfigurationGetParams, PermissionConfigurationGetResult;
    PermissionRuleDelete = "permission.rule.delete", Mutation, Stateless, false, false, PermissionRuleDeleteParams, PermissionRuleDeleteResult;
    PermissionRuleSave = "permission.rule.save", Mutation, Stateless, false, false, PermissionRuleSaveParams, PermissionRuleSaveResult;
    PermissionRuleSetList = "permissionRuleSet.list", Read, Stateless, false, true, PermissionRuleSetListParams, PermissionRuleSetListResult;
    ProjectConfigurationHealth = "project.configuration.health", Read, Stateless, false, false, ProjectConfigurationHealthParams, ProjectConfigurationHealthResult;
    ProjectConfigurationResolve = "project.configuration.resolve", Mutation, Stateless, false, false, ProjectConfigurationResolveParams, ProjectConfigurationResolveResult;
    ProjectCreate = "project.create", Mutation, Stateless, false, false, ProjectCreateParams, ProjectCreateResult;
    ProjectDelete = "project.delete", Mutation, Stateless, false, false, ProjectDeleteParams, ProjectDeleteResult;
    ProjectGet = "project.get", Read, Stateless, false, false, ProjectGetParams, ProjectGetResult;
    ProjectList = "project.list", Read, Stateless, false, false, ProjectListParams, ProjectListResult;
    ProjectOpenEditor = "project.openEditor", Mutation, Stateless, false, false, ProjectOpenEditorParams, ProjectOpenEditorResult;
    ProjectOpenTerminal = "project.openTerminal", Mutation, Stateless, false, false, ProjectOpenTerminalParams, ProjectOpenTerminalResult;
    ProjectUpdate = "project.update", Mutation, Stateless, false, false, ProjectUpdateParams, ProjectUpdateResult;
    PromptSuggestionCreate = "promptSuggestion.create", Mutation, Stateless, false, false, PromptSuggestionCreateParams, PromptSuggestionCreateResult;
    PromptSuggestionEnabledUpdate = "promptSuggestion.enabled.update", Mutation, Stateless, false, false, PromptSuggestionEnabledUpdateParams, PromptSuggestionEnabledUpdateResult;
    PromptSuggestionListForProject = "promptSuggestion.listForProject", Read, Stateless, false, false, PromptSuggestionListForProjectParams, PromptSuggestionListForProjectResult;
    PromptSuggestionProjectFileTrust = "promptSuggestion.projectFile.trust", Mutation, Stateless, false, false, PromptSuggestionProjectFileTrustParams, PromptSuggestionProjectFileTrustResult;
    PromptSuggestionStatusesList = "promptSuggestion.statuses.list", Read, Stateless, false, true, PromptSuggestionStatusesListParams, PromptSuggestionStatusesListResult;
    ProviderCatalogCustomDelete = "providerCatalog.custom.delete", Mutation, Stateless, false, false, ProviderCatalogCustomDeleteParams, ProviderCatalogCustomDeleteResult;
    ProviderCatalogCustomUpsert = "providerCatalog.custom.upsert", Mutation, Stateless, false, false, ProviderCatalogCustomUpsertParams, ProviderCatalogCustomUpsertResult;
    ProviderCatalogGet = "providerCatalog.get", Read, Stateless, false, true, ProviderCatalogGetParams, ProviderCatalogGetResult;
    ProviderCatalogModelDelete = "providerCatalog.model.delete", Mutation, Stateless, false, false, ProviderCatalogModelDeleteParams, ProviderCatalogModelDeleteResult;
    ProviderCatalogModelUpsert = "providerCatalog.model.upsert", Mutation, Stateless, false, false, ProviderCatalogModelUpsertParams, ProviderCatalogModelUpsertResult;
    ScratchNoteCreate = "scratchNote.create", Mutation, Stateless, false, false, ScratchNoteCreateParams, ScratchNoteCreateResult;
    ScratchNoteDelete = "scratchNote.delete", Mutation, Stateless, false, false, ScratchNoteDeleteParams, ScratchNoteDeleteResult;
    ScratchNoteList = "scratchNote.list", Read, Stateless, false, false, ScratchNoteListParams, ScratchNoteListResult;
    ScratchNoteUpdate = "scratchNote.update", Mutation, Stateless, false, false, ScratchNoteUpdateParams, ScratchNoteUpdateResult;
    SettingsGet = "settings.get", Read, Stateless, false, true, SettingsGetParams, SettingsGetResult;
    SettingsUpdate = "settings.update", Mutation, Stateless, false, false, SettingsUpdateParams, SettingsUpdateResult;
    SkillList = "skill.list", Read, Stateless, false, true, SkillListParams, SkillListResult;
    SkillReview = "skill.review", Read, Stateless, false, false, SkillReviewParams, SkillReviewResult;
    SpeechStatus = "speech.status", Read, Stateless, false, true, SpeechStatusParams, SpeechStatusResult;
    SpeechUnload = "speech.unload", Mutation, Stateless, false, true, SpeechUnloadParams, SpeechUnloadResult;
    StatusLatestReleaseGet = "status.latestRelease.get", Read, Stateless, false, true, StatusLatestReleaseGetParams, StatusLatestReleaseGetResult;
    StorageCleanup = "storage.cleanup", AcceptedAsync, Stateless, false, false, StorageCleanupParams, StorageCleanupResult;
    StorageInfo = "storage.info", Read, Stateless, false, true, StorageInfoParams, StorageInfoResult;
    StorageUsageGet = "storage.usage.get", Read, Stateless, false, true, StorageUsageGetParams, StorageUsageGetResult;
    ToolList = "tool.list", Read, Stateless, false, true, ToolListParams, ToolListResult;
    ToolCallGetDetails = "toolCall.getDetails", Read, Stateless, false, false, ToolCallGetDetailsParams, ToolCallGetDetailsResult;
    TranscriptionStatus = "transcription.status", Read, Stateless, false, true, TranscriptionStatusParams, TranscriptionStatusResult;
    TranscriptionUnload = "transcription.unload", Mutation, Stateless, false, true, TranscriptionUnloadParams, TranscriptionUnloadResult;
    UsageSubscriptionGet = "usage.subscription.get", Read, Stateless, false, true, UsageSubscriptionGetParams, UsageSubscriptionGetResult;
}

/// The operations of `/ws/conversations`. All others belong to `/ws/workbench`.
pub const CONVERSATION_METHODS: &[&str] = &[
    "agentConfiguration.get",
    "agentConfiguration.save",
    "agentConfiguration.getEffective",
    "agentConfiguration.resolveProject",
    "conversationDefaults.get",
    "conversationDefaults.save",
    "conversation.previewAgentProfile",
    "toolCall.getDetails",
    "project.create",
    "project.list",
    "project.get",
    "project.update",
    "project.delete",
    "conversation.create",
    "conversation.list",
    "conversation.getSnapshot",
    "conversation.getUsage",
    "conversation.previewSystemPrompt",
    "conversation.getHistory",
    "conversation.getTree",
    "conversation.getEventsSince",
    "conversation.setAgentProfile",
    "conversation.configure",
    "conversation.update",
    "conversation.selectHead",
    "conversation.fork",
    "conversation.compact",
    "conversation.cancelCompaction",
    "conversation.delete",
    "conversation.pause",
    "conversation.resume",
    "conversation.retryResponse",
    "conversation.stop",
    "conversation.forcePush",
    "conversation.continue",
    "input.submit",
    "input.cancel",
    "interaction.resolve",
    "asyncBash.logs",
    "asyncBash.cancel",
    "model.list",
    "permissionRuleSet.list",
    "permission.configuration.get",
    "permission.rule.save",
    "permission.rule.delete",
    "skill.list",
    "configuration.attention",
    "configuration.review",
    "configuration.decide",
    "skill.review",
    "tool.list",
    "completion.slash.list",
];
