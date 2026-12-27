#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StatusResponseMobileHttps {
    #[contract(int, range(gt = 0))]
    pub port: u64,
    #[contract(url)]
    pub url: ::std::string::String,
    #[contract(url)]
    #[serde(rename = "caCertUrl")]
    pub ca_cert_url: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StatusResponseStorage {
    pub home: ::std::string::String,
    #[serde(rename = "userHome")]
    pub user_home: ::std::string::String,
    #[serde(rename = "sqlitePath")]
    pub sqlite_path: ::std::string::String,
    #[serde(rename = "indexHealthy")]
    pub index_healthy: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StatusResponseCapabilities {
    #[serde(rename = "applicationLogs")]
    pub application_logs: bool,
}

string_enum!(PythonRuntimeStatusSource {
    Manual = "manual",
    Path = "path",
    WindowsLauncher = "windows_launcher",
    Uv = "uv",
    Unavailable = "unavailable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PythonRuntimeStatus {
    pub available: bool,
    pub source: PythonRuntimeStatusSource,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub executable: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub version: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
}

string_enum!(ExternalEditorStatusSource {
    Path = "path",
    App = "app",
    KnownPath = "known_path",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ExternalEditorStatus {
    pub available: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub source: ::std::option::Option<ExternalEditorStatusSource>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub executable: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ExternalEditorStatuses {
    pub vscode: ExternalEditorStatus,
    pub zed: ExternalEditorStatus,
}

string_enum!(ExternalTerminalStatusSource {
    Path = "path",
    System = "system",
    KnownPath = "known_path",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ExternalTerminalStatus {
    pub available: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub source: ::std::option::Option<ExternalTerminalStatusSource>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub executable: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StatusResponseRuntime {
    pub python: PythonRuntimeStatus,
    pub editors: ExternalEditorStatuses,
    pub terminal: ExternalTerminalStatus,
}

string_enum!(ManagedResourceContainmentStatusBackend {
    CgroupV2 = "cgroup_v2",
    WindowsJob = "windows_job",
    ProcessGroup = "process_group",
});

string_enum!(ManagedResourceContainmentStatusEnforcement {
    Required = "required",
    BestEffort = "best_effort",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ManagedResourceContainmentStatus {
    pub backend: ManagedResourceContainmentStatusBackend,
    #[serde(rename = "hardLimitsAvailable")]
    pub hard_limits_available: bool,
    pub enforcement: ManagedResourceContainmentStatusEnforcement,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub detail: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StatusResponse {
    #[contract(starts_with = "daemon_")]
    #[serde(rename = "daemonId")]
    pub daemon_id: ::std::string::String,
    pub version: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[serde(rename = "dataDir")]
    pub data_dir: ::std::string::String,
    #[serde(
        rename = "mobileHttps",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mobile_https: ::std::option::Option<StatusResponseMobileHttps>,
    pub tunnel: TunnelStatus,
    pub storage: StatusResponseStorage,
    pub capabilities: StatusResponseCapabilities,
    pub runtime: StatusResponseRuntime,
    #[serde(rename = "resourceContainment")]
    pub resource_containment: ManagedResourceContainmentStatus,
}

string_enum!(ServerLifecycleState {
    Starting = "starting",
    Upgrading = "upgrading",
    Ready = "ready",
    Failed = "failed",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ServerLifecycleProgress {
    pub step: ::std::string::String,
    pub label: ::std::string::String,
    #[contract(range(min = 0))]
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub done: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub total: ::std::option::Option<f64>,
}

string_enum!(ServerLifecycleDiscardableKind {
    Conversation = "conversation",
    Configuration = "configuration",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ServerLifecycleDiscardable {
    pub kind: ServerLifecycleDiscardableKind,
    pub id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    pub reason: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ServerLifecycleFailure {
    pub code: ::std::string::String,
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub step: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub phase: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "reportPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub report_path: ::std::option::Option<::std::string::String>,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub discardable: ::std::option::Option<::std::vec::Vec<ServerLifecycleDiscardable>>,
    #[serde(
        rename = "rollbackAvailable",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub rollback_available: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ServerLifecycle {
    pub state: ServerLifecycleState,
    pub version: ::std::string::String,
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub progress: ::std::option::Option<ServerLifecycleProgress>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub failure: ::std::option::Option<ServerLifecycleFailure>,
}

string_enum!(UpgradeReportSetAsideKind {
    Conversation = "conversation",
    Configuration = "configuration",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UpgradeReportSetAside {
    pub kind: UpgradeReportSetAsideKind,
    pub id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    pub reason: ::std::string::String,
    #[serde(rename = "quarantinePath")]
    pub quarantine_path: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UpgradeReportLoss {
    pub reason: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UpgradeReport {
    #[contract(regex = r#"^\d{4}-[a-z0-9-]+$"#)]
    pub step: ::std::string::String,
    pub description: ::std::string::String,
    #[serde(rename = "completedAt")]
    pub completed_at: ::std::string::String,
    #[serde(rename = "setAside")]
    pub set_aside: ::std::vec::Vec<UpgradeReportSetAside>,
    pub losses: ::std::vec::Vec<UpgradeReportLoss>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct UpgradeReportList {
    pub reports: ::std::vec::Vec<UpgradeReport>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct StatusLatestReleaseGetParams(
    pub ::serde_json::Map<::std::string::String, ::serde_json::Value>,
);
newtype!(StatusLatestReleaseGetParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StatusLatestReleaseGetResult {
    #[contract(len(min = 1))]
    pub version: ::std::string::String,
    #[contract(url)]
    #[serde(rename = "releaseUrl")]
    pub release_url: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "publishedAt")]
    pub published_at: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StatusStorageInfoCounts {
    #[contract(int, range(min = 0))]
    pub projects: u64,
    #[contract(int, range(min = 0))]
    pub conversations: u64,
    #[contract(int, range(min = 0))]
    pub agents: u64,
    #[contract(int, range(min = 0))]
    pub events: u64,
    #[contract(int, range(min = 0))]
    pub launches: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StatusStorageInfo {
    #[serde(rename = "dataDir")]
    pub data_dir: ::std::string::String,
    #[serde(rename = "sqlitePath")]
    pub sqlite_path: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub counts: ::std::option::Option<StatusStorageInfoCounts>,
}

string_enum!(ServerHealthStatus {
    Ok = "ok",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ServerHealth {
    pub status: ServerHealthStatus,
    pub version: ::std::string::String,
    pub lifecycle: ServerLifecycleState,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ServerLifecycleRetryRequest {
    #[contract(items(min = 1), each(len(min = 1)))]
    #[serde(
        rename = "discardIds",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub discard_ids: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

string_enum!(ServerStartingErrorError {
    Starting = "starting",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ServerStartingError {
    pub error: ServerStartingErrorError,
    pub lifecycle: ServerLifecycle,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DaemonFileMobileHttps {
    #[contract(int, range(gt = 0))]
    pub port: u64,
    #[contract(url)]
    pub url: ::std::string::String,
    #[contract(url)]
    #[serde(rename = "caCertUrl")]
    pub ca_cert_url: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DaemonFile {
    #[contract(starts_with = "daemon_")]
    #[serde(rename = "daemonId")]
    pub daemon_id: ::std::string::String,
    #[contract(int, range(gt = 0))]
    pub pid: u64,
    pub host: ::std::string::String,
    #[contract(int, range(gt = 0))]
    pub port: u64,
    #[contract(url)]
    pub url: ::std::string::String,
    #[serde(
        rename = "mobileHttps",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mobile_https: ::std::option::Option<DaemonFileMobileHttps>,
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(
        rename = "lastHeartbeatAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_heartbeat_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(
        rename = "crashReportedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub crash_reported_at: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "crashReportPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub crash_report_path: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub argv: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(rename = "dataDir")]
    pub data_dir: ::std::string::String,
    pub version: ::std::string::String,
}

pub type StorageInfoResult = StatusStorageInfo;
