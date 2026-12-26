#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(StorageCategoryKey {
    Database = "database",
    Payloads = "payloads",
    Images = "images",
    Plans = "plans",
    AgentResources = "agentResources",
    Logs = "logs",
    CrashReports = "crashReports",
    Cache = "cache",
    TemporaryFiles = "temporaryFiles",
    Migrations = "migrations",
    Backups = "backups",
    ConfigurationIdentity = "configurationIdentity",
    Other = "other",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StorageCategoryUsage {
    pub key: StorageCategoryKey,
    pub label: ::std::string::String,
    pub description: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "fileCount")]
    pub file_count: u64,
    pub cleanable: bool,
    pub protected: bool,
}

string_enum!(StorageCleanupTarget {
    Conversations = "conversations",
    DatedLogs = "datedLogs",
    RotatedEventLog = "rotatedEventLog",
    CrashReports = "crashReports",
    Cache = "cache",
    Tmp = "tmp",
});

string_enum!(StorageCleanupTargetUsageEstimate {
    Exact = "exact",
    UpTo = "upTo",
    Unknown = "unknown",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StorageCleanupTargetUsage {
    pub target: StorageCleanupTarget,
    #[contract(int, range(min = 0))]
    pub bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "itemCount")]
    pub item_count: u64,
    pub estimate: StorageCleanupTargetUsageEstimate,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StorageUsageResponseDatabase {
    #[contract(int, range(min = 0))]
    #[serde(rename = "dbBytes")]
    pub db_bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "walBytes")]
    pub wal_bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "shmBytes")]
    pub shm_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LargestConversationUsage {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    pub title: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StorageUsageResponseConversations {
    #[contract(int, range(min = 0))]
    pub total: u64,
    pub largest: ::std::vec::Vec<LargestConversationUsage>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StorageUsageResponse {
    #[serde(rename = "homeDir")]
    pub home_dir: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "generatedAt")]
    pub generated_at: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(rename = "totalBytes")]
    pub total_bytes: u64,
    pub categories: ::std::vec::Vec<StorageCategoryUsage>,
    #[serde(rename = "cleanupTargets")]
    pub cleanup_targets: ::std::vec::Vec<StorageCleanupTargetUsage>,
    pub database: StorageUsageResponseDatabase,
    pub conversations: StorageUsageResponseConversations,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(check = "domains::cleanup_request")]
pub struct StorageCleanupRequest {
    #[contract(int, range(gt = 0, max = 3650))]
    #[serde(
        rename = "conversationsOlderThanDays",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversations_older_than_days: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0, max = 3650))]
    #[serde(
        rename = "logsOlderThanDays",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub logs_older_than_days: ::std::option::Option<u64>,
    #[serde(
        rename = "truncateEventLog",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub truncate_event_log: ::std::option::Option<bool>,
    #[serde(
        rename = "clearCrashReports",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub clear_crash_reports: ::std::option::Option<bool>,
    #[serde(
        rename = "clearCache",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub clear_cache: ::std::option::Option<bool>,
    #[serde(
        rename = "clearTmp",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub clear_tmp: ::std::option::Option<bool>,
}

string_enum!(StorageCleanupResultTypeOutcome {
    Succeeded = "succeeded",
    Failed = "failed",
    Cancelled = "cancelled",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StorageCleanupResultType {
    pub target: StorageCleanupTarget,
    pub outcome: StorageCleanupResultTypeOutcome,
    #[contract(int, range(min = 0))]
    #[serde(rename = "freedBytes")]
    pub freed_bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "removedItems")]
    pub removed_items: u64,
    #[contract(int, range(min = 0))]
    pub skipped: u64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub note: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct StorageUsageGetParams {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub force: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct StorageInfoParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(StorageInfoParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CurrentHomeMigrationApproval {
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub fingerprint: ::std::string::String,
    #[contract(each(len(min = 1)))]
    #[serde(rename = "approvedIssueIds")]
    pub approved_issue_ids: ::std::vec::Vec<::std::string::String>,
}

string_enum!(CurrentHomeMigrationPlanFormat {
    NerveCurrentHomeMigrationPlan = "nerve-current-home-migration-plan",
});

string_enum!(HomeMigrationIssueScope {
    Conversation = "conversation",
    Global = "global",
});

string_enum!(HomeMigrationIssueDisposition {
    Skippable = "skippable",
    Required = "required",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationIssue {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "migrationId")]
    pub migration_id: ::std::string::String,
    pub scope: HomeMigrationIssueScope,
    pub disposition: HomeMigrationIssueDisposition,
    #[contract(len(min = 1))]
    pub code: ::std::string::String,
    #[contract(len(min = 1))]
    pub reason: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "conversationTitle",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_title: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CurrentHomeMigrationPlan {
    pub format: CurrentHomeMigrationPlanFormat,
    pub version: crate::lit::Int<1>,
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub fingerprint: ::std::string::String,
    #[contract(each(len(min = 1)))]
    #[serde(rename = "migrationIds")]
    pub migration_ids: ::std::vec::Vec<::std::string::String>,
    pub issues: ::std::vec::Vec<HomeMigrationIssue>,
}

string_enum!(CurrentHomeMigrationReportFormat {
    NerveCurrentHomeMigration = "nerve-current-home-migration",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CurrentHomeMigrationReportSkippedConversationsItem {
    #[contract(len(min = 1))]
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "issueId")]
    pub issue_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub code: ::std::string::String,
    #[contract(len(min = 1))]
    pub reason: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CurrentHomeMigrationReport {
    pub format: CurrentHomeMigrationReportFormat,
    pub version: crate::lit::Int<1>,
    #[contract(each(len(min = 1)))]
    #[serde(rename = "migrationIds")]
    pub migration_ids: ::std::vec::Vec<::std::string::String>,
    #[serde(rename = "skippedConversations")]
    pub skipped_conversations: ::std::vec::Vec<CurrentHomeMigrationReportSkippedConversationsItem>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "backupPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub backup_path: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationApproval {
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub fingerprint: ::std::string::String,
    #[contract(each(len(min = 1)))]
    #[serde(rename = "approvedQuarantineIds")]
    pub approved_quarantine_ids: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationCounts {
    #[contract(int, range(min = 0))]
    pub conversations: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "conversationRecords")]
    pub conversation_records: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "durableEvents")]
    pub durable_events: u64,
    #[contract(int, range(min = 0))]
    pub projects: u64,
    #[contract(int, range(min = 0))]
    pub agents: u64,
    #[contract(int, range(min = 0))]
    pub payloads: u64,
    #[contract(int, range(min = 0))]
    pub plans: u64,
    #[contract(int, range(min = 0))]
    pub credentials: u64,
}

string_enum!(HomeMigrationFailureReportFormat {
    NerveHomeMigrationFailure = "nerve-home-migration-failure",
});

string_enum!(HomeMigrationFailurePhase {
    Lock = "lock",
    Inspect = "inspect",
    Plan = "plan",
    Preflight = "preflight",
    Stage = "stage",
    Apply = "apply",
    Validate = "validate",
    Sweep = "sweep",
    Approval = "approval",
    Promote = "promote",
    Cleanup = "cleanup",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationFailure {
    #[contract(len(min = 1))]
    pub code: ::std::string::String,
    pub phase: HomeMigrationFailurePhase,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    pub retryable: bool,
    #[contract(len(min = 1))]
    #[serde(
        rename = "stepId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub step_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "recordKey",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub record_key: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "appVersion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub app_version: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "gitSha",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub git_sha: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cause: ::std::option::Option<::std::string::String>,
}

string_enum!(HomeMigrationStepKind {
    Schema = "schema",
    Data = "data",
    Files = "files",
    Config = "config",
});

string_enum!(HomeMigrationStepStage {
    Draft = "draft",
    Final = "final",
    Released = "released",
});

string_enum!(HomeMigrationStepSummaryStatus {
    Pending = "pending",
    Applied = "applied",
    Adopted = "adopted",
    Drifted = "drifted",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationStepSummary {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub ordinal: u64,
    #[contract(len(min = 1))]
    pub description: ::std::string::String,
    pub kind: HomeMigrationStepKind,
    pub stage: HomeMigrationStepStage,
    pub status: HomeMigrationStepSummaryStatus,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "durationMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub duration_ms: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    pub quarantined: u64,
}

string_enum!(HomeMigrationQuarantineUnit {
    Record = "record",
    Conversation = "conversation",
    Config = "config",
    File = "file",
});

string_enum!(HomeMigrationRecordClass {
    Derived = "derived",
    UserContent = "user-content",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationQuarantineEntrySummary {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "sourceStep")]
    pub source_step: ::std::string::String,
    pub unit: HomeMigrationQuarantineUnit,
    #[serde(rename = "recordClass")]
    pub record_class: HomeMigrationRecordClass,
    #[contract(len(min = 1))]
    pub source: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "sourceKey")]
    pub source_key: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub reason: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(rename = "affectedRecords")]
    pub affected_records: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "affectedBytes")]
    pub affected_bytes: u64,
    #[serde(rename = "requiresApproval")]
    pub requires_approval: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationQuarantineSummary {
    pub entries: ::std::vec::Vec<HomeMigrationQuarantineEntrySummary>,
    #[contract(int, range(min = 0))]
    pub total: u64,
    #[contract(int, range(min = 0))]
    pub derived: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "userContent")]
    pub user_content: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "affectedRecords")]
    pub affected_records: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "affectedBytes")]
    pub affected_bytes: u64,
    #[serde(rename = "requiresApproval")]
    pub requires_approval: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationFailureReport {
    pub format: HomeMigrationFailureReportFormat,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1))]
    #[serde(rename = "runId")]
    pub run_id: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(
        rename = "planFingerprint",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub plan_fingerprint: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "failedAt")]
    pub failed_at: ::std::string::String,
    pub failure: HomeMigrationFailure,
    pub steps: ::std::vec::Vec<HomeMigrationStepSummary>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quarantine: ::std::option::Option<HomeMigrationQuarantineSummary>,
}

string_enum!(HomeMigrationPlannerOutcome {
    Ahead = "ahead",
    Invalid = "invalid",
    Corrupt = "corrupt",
    Drift = "drift",
    Pending = "pending",
    Sweep = "sweep",
    Current = "current",
});

string_enum!(HomeMigrationProgressPhase {
    Lock = "lock",
    Inspect = "inspect",
    Plan = "plan",
    Preflight = "preflight",
    Stage = "stage",
    Configuration = "configuration",
    Conversations = "conversations",
    Files = "files",
    Apply = "apply",
    Validate = "validate",
    Verify = "verify",
    Sweep = "sweep",
    Approval = "approval",
    Promote = "promote",
    Cleanup = "cleanup",
    Complete = "complete",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "domains::migration_progress")]
pub struct HomeMigrationProgress {
    pub phase: HomeMigrationProgressPhase,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub completed: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub total: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub step: ::std::option::Option<HomeMigrationStepSummary>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quarantine: ::std::option::Option<HomeMigrationQuarantineSummary>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub failure: ::std::option::Option<HomeMigrationFailure>,
}

string_enum!(HomeMigrationReportFormat {
    NerveHomeMigration = "nerve-home-migration",
});

string_enum!(HomeMigrationReportSourceFormat {
    NerveWorkbenchState = "nerve-workbench-state",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationReport {
    pub format: HomeMigrationReportFormat,
    pub version: crate::lit::Int<1>,
    #[serde(rename = "sourceFormat")]
    pub source_format: HomeMigrationReportSourceFormat,
    #[serde(rename = "sourceVersion")]
    pub source_version: crate::lit::Int<2>,
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "completedAt")]
    pub completed_at: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "backupPath")]
    pub backup_path: ::std::string::String,
    pub counts: HomeMigrationCounts,
    pub warnings: ::std::vec::Vec<::std::string::String>,
}

string_enum!(HomeMigrationResultFormat {
    NerveHomeMigrationResult = "nerve-home-migration-result",
});

string_enum!(HomeMigrationResultOutcome {
    Current = "current",
    Migrated = "migrated",
    Swept = "swept",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HomeMigrationResult {
    pub format: HomeMigrationResultFormat,
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1))]
    #[serde(rename = "runId")]
    pub run_id: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(rename = "planFingerprint")]
    pub plan_fingerprint: ::std::string::String,
    pub outcome: HomeMigrationResultOutcome,
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "completedAt")]
    pub completed_at: ::std::string::String,
    pub steps: ::std::vec::Vec<HomeMigrationStepSummary>,
    pub quarantine: HomeMigrationQuarantineSummary,
    #[contract(len(min = 1))]
    #[serde(
        rename = "snapshotPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub snapshot_path: ::std::option::Option<::std::string::String>,
}

string_enum!(LegacyV2HomeMarkerFormat {
    NerveWorkbenchState = "nerve-workbench-state",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LegacyV2HomeMarker {
    pub format: LegacyV2HomeMarkerFormat,
    pub version: crate::lit::Int<2>,
}

string_enum!(UnifiedHomeMigrationPlanFormat {
    NerveHomeMigrationPlan = "nerve-home-migration-plan",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct UnifiedHomeMigrationPlan {
    pub format: UnifiedHomeMigrationPlanFormat,
    pub version: crate::lit::Int<1>,
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub fingerprint: ::std::string::String,
    pub outcome: HomeMigrationPlannerOutcome,
    #[serde(rename = "homeClass")]
    pub home_class: NerveHomeClass,
    #[contract(len(min = 1))]
    #[serde(rename = "buildId")]
    pub build_id: ::std::string::String,
    pub steps: ::std::vec::Vec<HomeMigrationStepSummary>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub quarantine: ::std::option::Option<HomeMigrationQuarantineSummary>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "requiredBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub required_bytes: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "availableBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub available_bytes: ::std::option::Option<u64>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub failure: ::std::option::Option<HomeMigrationFailure>,
}

pub type StorageUsageGetResult = StorageUsageResponse;

pub type StorageCleanupParams = StorageCleanupRequest;

pub type MaintenanceOperationResultTargetsItemOutcome = StorageCleanupResultTypeOutcome;
