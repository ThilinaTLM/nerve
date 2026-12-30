// The event catalog of Protocol v1.
use crate::*;

/// Every event, in the order of the reference catalog.
pub const EVENTS: &[EventSpec] = &[
    EventSpec {
        name: "conversationDefaults.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "agentConfiguration.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.event",
        delivery: Delivery::Sequenced,
        supersedable: false,
        scope: &["conversationId"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.head",
        delivery: Delivery::Ephemeral,
        supersedable: true,
        scope: &["conversationId"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId", "summary.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.deleted",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId", "conversationId"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.config",
        delivery: Delivery::Ephemeral,
        supersedable: true,
        scope: &["conversationId"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.toolCall",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["conversationId", "toolCall.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.queue",
        delivery: Delivery::Ephemeral,
        supersedable: true,
        scope: &["conversationId"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.asyncBash",
        delivery: Delivery::Ephemeral,
        supersedable: true,
        scope: &["conversationId"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.compaction",
        delivery: Delivery::Ephemeral,
        supersedable: true,
        scope: &["conversationId"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Content,
    },
    EventSpec {
        name: "conversation.live",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["conversationId"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "prompt_suggestions.enabled_updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["definitionKey"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "prompt_suggestions.created",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["definitionKey"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "promptTemplates.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "agentProfiles.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "launch.created",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.started",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.ready",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.stop_requested",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.completed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.failed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.timed_out",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.readiness_failed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.cancelled",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.runtime_updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launch.id"],
        coalescing: None,
        guard: Guard::Content,
    },
    EventSpec {
        name: "launch.removed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launchId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "launch.output",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["launchId", "stream"],
        coalescing: Some(Coalescing::ConcatDelta {
            field: "text",
            offset_field: None,
            max_chars: 16384,
        }),
        guard: Guard::Public,
    },
    EventSpec {
        name: "scratchNote.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "launchCatalog.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "filesystem.project.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
    EventSpec {
        name: "git.workspace.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "github.pr.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId", "repo"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
    EventSpec {
        name: "github.issue.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId", "repo"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
    EventSpec {
        name: "project.configuration.health",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "project.created",
        delivery: Delivery::Sequenced,
        supersedable: false,
        scope: &["project.id"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "project.deleted",
        delivery: Delivery::Sequenced,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "project.permissions.updated",
        delivery: Delivery::Sequenced,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "project.conversations.pruned",
        delivery: Delivery::Sequenced,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "settings.updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "applicationConfiguration.updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "access.device_paired",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["device.id"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "access.device_revoked",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["deviceId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "access.tunnel_changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "access.iroh_changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "providers.catalog_changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["provider"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "auth.providers_changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["provider"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "auth.oauth_login_succeeded",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["flow.flowId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "auth.oauth_login_failed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["flow.flowId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "auth.oauth_flow_updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["flow.flowId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "accounts.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["accountId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "accounts.health_changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["accountId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "auth.credential_deleted",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["provider"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "secrets.provider_key_set",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["provider"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "secrets.provider_key_deleted",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["provider"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "extensions.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "extensions.panels.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "extensions.store.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "mcp.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "configuration.decided",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "daemon.started",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["daemonId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "daemon.stopped",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["daemonId"],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "maintenance.updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["operation.id"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
    EventSpec {
        name: "activity.updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["activity.id"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
    EventSpec {
        name: "backgroundJobs.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["job.id"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
    EventSpec {
        name: "packs.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["pack.id"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
    EventSpec {
        name: "speech.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "transcription.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &[],
        coalescing: None,
        guard: Guard::Public,
    },
    EventSpec {
        name: "completion.changed",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["projectId", "conversationId"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
    EventSpec {
        name: "usage.subscription.updated",
        delivery: Delivery::Ephemeral,
        supersedable: false,
        scope: &["provider"],
        coalescing: Some(Coalescing::LatestByScope),
        guard: Guard::Public,
    },
];

impl crate::Notice for ConversationChangedNotice {
    const TYPE: &'static str = "conversation.changed";
}

impl crate::Notice for ConversationDeletedNotice {
    const TYPE: &'static str = "conversation.deleted";
}

impl crate::Notice for ConversationHeadNotice {
    const TYPE: &'static str = "conversation.head";
}

impl crate::Notice for ConversationLiveNotice {
    const TYPE: &'static str = "conversation.live";
}

impl crate::Notice for ConversationToolCallNotice {
    const TYPE: &'static str = "conversation.toolCall";
}

impl crate::Notice for ConversationQueueNotice {
    const TYPE: &'static str = "conversation.queue";
}

impl crate::Notice for ConversationAsyncBashNotice {
    const TYPE: &'static str = "conversation.asyncBash";
}

impl crate::Notice for ConversationCompactionNotice {
    const TYPE: &'static str = "conversation.compaction";
}

impl crate::Notice for AgentConfigurationChangedNotice {
    const TYPE: &'static str = "agentConfiguration.changed";
}

impl crate::Notice for ConversationDefaultsChangedNotice {
    const TYPE: &'static str = "conversationDefaults.changed";
}

impl crate::Notice for StorageCleanupResult {
    const TYPE: &'static str = "maintenance.updated";
}

impl crate::Notice for ApplicationConfigurationUpdatedNotice {
    const TYPE: &'static str = "applicationConfiguration.updated";
}

impl crate::Notice for BackgroundJobsChangedNotice {
    const TYPE: &'static str = "backgroundJobs.changed";
}

impl crate::Notice for SpeechChangedNotice {
    const TYPE: &'static str = "speech.changed";
}

impl crate::Notice for PacksChangedNotice {
    const TYPE: &'static str = "packs.changed";
}

impl crate::Notice for AccessTunnelChangedNotice {
    const TYPE: &'static str = "access.tunnel_changed";
}

impl crate::Notice for AccessIrohChangedNotice {
    const TYPE: &'static str = "access.iroh_changed";
}

impl crate::Notice for ActivityUpdatedNotice {
    const TYPE: &'static str = "activity.updated";
}

impl crate::Notice for UsageSubscriptionUpdatedNotice {
    const TYPE: &'static str = "usage.subscription.updated";
}

impl crate::Notice for GitWorkspaceChangedNotice {
    const TYPE: &'static str = "git.workspace.changed";
}

impl crate::Notice for FilesystemProjectChangedNotice {
    const TYPE: &'static str = "filesystem.project.changed";
}

impl crate::Notice for GithubPrChangedNotice {
    const TYPE: &'static str = "github.pr.changed";
}

impl crate::Notice for GithubIssueChangedNotice {
    const TYPE: &'static str = "github.issue.changed";
}

impl crate::Notice for ConfigurationDecidedNotice {
    const TYPE: &'static str = "configuration.decided";
}

impl crate::Notice for SettingsUpdatedNotice {
    const TYPE: &'static str = "settings.updated";
}

impl crate::Notice for McpChangedNotice {
    const TYPE: &'static str = "mcp.changed";
}

impl crate::Notice for ExtensionsChangedNotice {
    const TYPE: &'static str = "extensions.changed";
}

impl crate::Notice for AccountsChangedNotice {
    const TYPE: &'static str = "accounts.changed";
}

impl crate::Notice for AccountsHealthChangedNotice {
    const TYPE: &'static str = "accounts.health_changed";
}

impl crate::Notice for ProvidersCatalogChangedNotice {
    const TYPE: &'static str = "providers.catalog_changed";
}

impl crate::Notice for AuthProvidersChangedNotice {
    const TYPE: &'static str = "auth.providers_changed";
}

impl crate::Notice for ConversationEventNotice {
    const TYPE: &'static str = "conversation.event";
}

impl crate::Notice for ConversationConfigNotice {
    const TYPE: &'static str = "conversation.config";
}

impl crate::Notice for PromptSuggestionsEnabledUpdatedNotice {
    const TYPE: &'static str = "prompt_suggestions.enabled_updated";
}

impl crate::Notice for PromptSuggestionsCreatedNotice {
    const TYPE: &'static str = "prompt_suggestions.created";
}

impl crate::Notice for PromptTemplatesChangedNotice {
    const TYPE: &'static str = "promptTemplates.changed";
}

impl crate::Notice for AgentProfilesChangedNotice {
    const TYPE: &'static str = "agentProfiles.changed";
}

impl crate::Notice for LaunchCreatedNotice {
    const TYPE: &'static str = "launch.created";
}

impl crate::Notice for LaunchStartedNotice {
    const TYPE: &'static str = "launch.started";
}

impl crate::Notice for LaunchReadyNotice {
    const TYPE: &'static str = "launch.ready";
}

impl crate::Notice for LaunchStopRequestedNotice {
    const TYPE: &'static str = "launch.stop_requested";
}

impl crate::Notice for LaunchCompletedNotice {
    const TYPE: &'static str = "launch.completed";
}

impl crate::Notice for LaunchFailedNotice {
    const TYPE: &'static str = "launch.failed";
}

impl crate::Notice for LaunchTimedOutNotice {
    const TYPE: &'static str = "launch.timed_out";
}

impl crate::Notice for LaunchReadinessFailedNotice {
    const TYPE: &'static str = "launch.readiness_failed";
}

impl crate::Notice for LaunchCancelledNotice {
    const TYPE: &'static str = "launch.cancelled";
}

impl crate::Notice for LaunchUpdatedNotice {
    const TYPE: &'static str = "launch.updated";
}

impl crate::Notice for LaunchRuntimeUpdatedNotice {
    const TYPE: &'static str = "launch.runtime_updated";
}

impl crate::Notice for LaunchRemovedNotice {
    const TYPE: &'static str = "launch.removed";
}

impl crate::Notice for LaunchOutputNotice {
    const TYPE: &'static str = "launch.output";
}

impl crate::Notice for ScratchNoteChangedNotice {
    const TYPE: &'static str = "scratchNote.changed";
}

impl crate::Notice for LaunchCatalogChangedNotice {
    const TYPE: &'static str = "launchCatalog.changed";
}

impl crate::Notice for ProjectConfigurationHealthNotice {
    const TYPE: &'static str = "project.configuration.health";
}

impl crate::Notice for ProjectCreatedNotice {
    const TYPE: &'static str = "project.created";
}

impl crate::Notice for ProjectDeletedNotice {
    const TYPE: &'static str = "project.deleted";
}

impl crate::Notice for ProjectPermissionsUpdatedNotice {
    const TYPE: &'static str = "project.permissions.updated";
}

impl crate::Notice for ProjectConversationsPrunedNotice {
    const TYPE: &'static str = "project.conversations.pruned";
}

impl crate::Notice for AccessDevicePairedNotice {
    const TYPE: &'static str = "access.device_paired";
}

impl crate::Notice for AccessDeviceRevokedNotice {
    const TYPE: &'static str = "access.device_revoked";
}

impl crate::Notice for AuthOauthLoginSucceededNotice {
    const TYPE: &'static str = "auth.oauth_login_succeeded";
}

impl crate::Notice for AuthOauthLoginFailedNotice {
    const TYPE: &'static str = "auth.oauth_login_failed";
}

impl crate::Notice for AuthOauthFlowUpdatedNotice {
    const TYPE: &'static str = "auth.oauth_flow_updated";
}

impl crate::Notice for AuthCredentialDeletedNotice {
    const TYPE: &'static str = "auth.credential_deleted";
}

impl crate::Notice for SecretsProviderKeySetNotice {
    const TYPE: &'static str = "secrets.provider_key_set";
}

impl crate::Notice for SecretsProviderKeyDeletedNotice {
    const TYPE: &'static str = "secrets.provider_key_deleted";
}

impl crate::Notice for ExtensionsPanelsChangedNotice {
    const TYPE: &'static str = "extensions.panels.changed";
}

impl crate::Notice for ExtensionsStoreChangedNotice {
    const TYPE: &'static str = "extensions.store.changed";
}

impl crate::Notice for DaemonStartedNotice {
    const TYPE: &'static str = "daemon.started";
}

impl crate::Notice for DaemonStoppedNotice {
    const TYPE: &'static str = "daemon.stopped";
}

impl crate::Notice for TranscriptionChangedNotice {
    const TYPE: &'static str = "transcription.changed";
}

impl crate::Notice for CompletionChangedNotice {
    const TYPE: &'static str = "completion.changed";
}
