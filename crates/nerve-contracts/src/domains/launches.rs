#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(LaunchStatus {
    Starting = "starting",
    Running = "running",
    Ready = "ready",
    Stopping = "stopping",
    Completed = "completed",
    Failed = "failed",
    TimedOut = "timed_out",
    Cancelled = "cancelled",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchEnvInfo {
    #[contract(each(len(min = 1)))]
    #[serde(default)]
    pub keys: ::std::vec::Vec<::std::string::String>,
    pub persisted: bool,
    #[serde(default = "crate::defaults::d26")]
    pub redacted: crate::lit::True,
}

string_enum!(LaunchReadinessOutcome {
    Pending = "pending",
    Ready = "ready",
    Timeout = "timeout",
    Exited = "exited",
    Unavailable = "unavailable",
    None = "none",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchReadiness {
    #[contract(url)]
    #[serde(
        rename = "readyUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ready_url: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "readyOnUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ready_on_url: ::std::option::Option<bool>,
    #[serde(
        rename = "readyPattern",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ready_pattern: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "timeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub timeout_ms: ::std::option::Option<u64>,
    pub outcome: LaunchReadinessOutcome,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matched: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(
        rename = "readyAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ready_at: ::std::option::Option<::std::string::String>,
}

string_enum!(LaunchRuntimeContainment {
    JobObject = "job-object",
    ProcessGroup = "process-group",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum LaunchRuntimeIdentity {
    #[serde(rename = "linux")]
    Linux {
        #[contract(int, range(min = 0))]
        #[serde(rename = "startTimeTicks")]
        start_time_ticks: u64,
    },
    #[serde(rename = "darwin")]
    Darwin {
        #[contract(starts_with = "darwin:")]
        #[serde(rename = "startFingerprint")]
        start_fingerprint: ::std::string::String,
    },
    #[serde(rename = "win32")]
    Win32 {
        #[contract(starts_with = "win32:")]
        #[serde(rename = "creationDate")]
        creation_date: ::std::string::String,
    },
}

string_enum!(LaunchListeningPortProtocol {
    Tcp = "tcp",
    Tcp6 = "tcp6",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchListeningPort {
    pub protocol: LaunchListeningPortProtocol,
    #[contract(len(min = 1))]
    pub address: ::std::string::String,
    #[contract(int, range(gt = 0, max = 65535))]
    pub port: u64,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "processGroupId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub process_group_id: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "processStartTimeTicks",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub process_start_time_ticks: ::std::option::Option<u64>,
    #[contract(datetime)]
    #[serde(rename = "detectedAt")]
    pub detected_at: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchRuntimeCapabilities {
    pub identity: bool,
    #[serde(rename = "processTree")]
    pub process_tree: bool,
    #[serde(rename = "listeningPorts")]
    pub listening_ports: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub detail: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchRuntime {
    pub version: crate::lit::Int<2>,
    #[contract(len(min = 1))]
    pub platform: ::std::string::String,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "childPid")]
    pub child_pid: u64,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "processGroupId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub process_group_id: ::std::option::Option<u64>,
    pub detached: bool,
    pub shell: bool,
    pub containment: LaunchRuntimeContainment,
    #[contract(datetime)]
    #[serde(rename = "spawnedAt")]
    pub spawned_at: ::std::string::String,
    pub identity: LaunchRuntimeIdentity,
    #[serde(
        rename = "listeningPorts",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub listening_ports: ::std::option::Option<::std::vec::Vec<LaunchListeningPort>>,
    pub capabilities: LaunchRuntimeCapabilities,
}

string_enum!(LaunchVisibility {
    Foreground = "foreground",
    Background = "background",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchRecord {
    #[contract(starts_with = "launch_")]
    pub id: ::std::string::String,
    #[contract(starts_with = "launchdef_")]
    #[serde(
        rename = "definitionId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub definition_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "displayName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub display_name: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "launchgrp_")]
    #[serde(
        rename = "groupId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub group_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "groupName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub group_name: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub cwd: ::std::string::String,
    #[contract(len(min = 1))]
    pub command: ::std::string::String,
    #[serde(
        rename = "envInfo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub env_info: ::std::option::Option<LaunchEnvInfo>,
    pub status: LaunchStatus,
    pub readiness: LaunchReadiness,
    #[contract(len(min = 1))]
    #[serde(rename = "stdoutPath")]
    pub stdout_path: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "stderrPath")]
    pub stderr_path: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "combinedPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub combined_path: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(rename = "logsPath")]
    pub logs_path: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(
        rename = "finishedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub finished_at: ::std::option::Option<::std::string::String>,
    #[contract(int)]
    #[serde(
        rename = "exitCode",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub exit_code: ::std::option::Option<::std::option::Option<i64>>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub signal: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "timeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub timeout_ms: ::std::option::Option<u64>,
    #[contract(starts_with = "launch_")]
    #[serde(
        rename = "restartedFromLaunchId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub restarted_from_launch_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "launch_")]
    #[serde(
        rename = "restartRootLaunchId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub restart_root_launch_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "restartGeneration",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub restart_generation: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<LaunchRuntime>,
    #[serde(default = "crate::defaults::d27")]
    pub visibility: LaunchVisibility,
}

string_enum!(LaunchLogEventStream {
    Stdout = "stdout",
    Stderr = "stderr",
});

string_enum!(LaunchLogEventLevel {
    Info = "info",
    Warn = "warn",
    Error = "error",
});

string_enum!(LaunchLogEventRawFidelity {
    Captured = "captured",
    Reconstructed = "reconstructed",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchLogEventRaw {
    #[contract(int, range(min = 0))]
    pub start: u64,
    #[contract(int, range(min = 0))]
    pub end: u64,
    #[contract(int, range(min = 0, max = 2))]
    #[serde(rename = "terminatorBytes")]
    pub terminator_bytes: u64,
    pub fidelity: LaunchLogEventRawFidelity,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchLogEvent {
    #[contract(int, range(gt = 0))]
    pub seq: u64,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub stream: LaunchLogEventStream,
    pub level: LaunchLogEventLevel,
    pub line: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub raw: ::std::option::Option<LaunchLogEventRaw>,
}

string_enum!(LaunchLogsResultStreamArtifactsFidelity {
    Captured = "captured",
    Reconstructed = "reconstructed",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchLogsResultStreamArtifacts {
    #[contract(len(min = 1))]
    #[serde(rename = "stdoutPath")]
    pub stdout_path: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "stderrPath")]
    pub stderr_path: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "eventsPath")]
    pub events_path: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "combinedPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub combined_path: ::std::option::Option<::std::string::String>,
    pub fidelity: LaunchLogsResultStreamArtifactsFidelity,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchLogsResult {
    pub launch: LaunchRecord,
    pub events: ::std::vec::Vec<LaunchLogEvent>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "nextCursor")]
    pub next_cursor: u64,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "firstSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub first_seq: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "lastSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_seq: ::std::option::Option<u64>,
    #[serde(rename = "hasMoreBefore")]
    pub has_more_before: bool,
    #[serde(rename = "hasMoreAfter")]
    pub has_more_after: bool,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "olderBeforeSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub older_before_seq: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "futureSinceSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub future_since_seq: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "originalEventCount",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub original_event_count: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "displayedEventCount",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub displayed_event_count: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "omittedEventCount",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub omitted_event_count: ::std::option::Option<u64>,
    #[serde(
        rename = "streamArtifacts",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub stream_artifacts: ::std::option::Option<LaunchLogsResultStreamArtifacts>,
    pub mode: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "previewPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub preview_path: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub truncated: ::std::option::Option<bool>,
}

string_enum!(LaunchPortConflictListenerProtocol {
    Tcp = "tcp",
    Tcp6 = "tcp6",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchPortConflictListener {
    pub protocol: LaunchPortConflictListenerProtocol,
    #[contract(len(min = 1))]
    pub address: ::std::string::String,
    #[contract(int, range(gt = 0, max = 65535))]
    pub port: u64,
    #[contract(int, range(gt = 0))]
    pub pid: u64,
    #[contract(len(min = 1))]
    pub identity: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "processName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub process_name: ::std::option::Option<::std::string::String>,
}

string_enum!(LaunchStartDefinitionResultVariant0Disposition {
    Started = "started",
    FocusedExisting = "focused_existing",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchStartDefinitionResultVariant0 {
    pub disposition: LaunchStartDefinitionResultVariant0Disposition,
    pub launch: LaunchRecord,
}

string_enum!(LaunchStartDefinitionResultVariant1Disposition {
    PortConflict = "port_conflict",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchStartDefinitionResultVariant1Conflict {
    #[contract(int, range(gt = 0, max = 65535))]
    pub port: u64,
    #[contract(items(min = 1))]
    pub listeners: ::std::vec::Vec<LaunchPortConflictListener>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchStartDefinitionResultVariant1 {
    pub disposition: LaunchStartDefinitionResultVariant1Disposition,
    pub conflict: LaunchStartDefinitionResultVariant1Conflict,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "disposition")]
pub enum LaunchStartDefinitionResult {
    Variant0(LaunchStartDefinitionResultVariant0),
    Variant1(LaunchStartDefinitionResultVariant1),
}
impl ::std::convert::From<LaunchStartDefinitionResultVariant0> for LaunchStartDefinitionResult {
    fn from(value: LaunchStartDefinitionResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<LaunchStartDefinitionResultVariant1> for LaunchStartDefinitionResult {
    fn from(value: LaunchStartDefinitionResultVariant1) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(LaunchSignal {
    Sigterm = "SIGTERM",
    Sigint = "SIGINT",
    Sigkill = "SIGKILL",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct StartLaunchRequest {
    #[contract(starts_with = "launchdef_")]
    #[serde(
        rename = "definitionId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub definition_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "definitionRunPolicy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub definition_run_policy: ::std::option::Option<LaunchDefinitionRunPolicy>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "displayName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub display_name: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "launchgrp_")]
    #[serde(
        rename = "groupId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub group_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "groupName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub group_name: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub cwd: ::std::string::String,
    #[contract(len(min = 1))]
    pub command: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub env: ::std::option::Option<crate::Record<::std::string::String>>,
    #[contract(url)]
    #[serde(
        rename = "readyUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ready_url: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "readyOnUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ready_on_url: ::std::option::Option<bool>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "readyPattern",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ready_pattern: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0, max = 60000))]
    #[serde(
        rename = "readyTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ready_timeout_ms: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(
        rename = "timeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub timeout_ms: ::std::option::Option<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct CancelLaunchRequest {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<LaunchSignal>,
    #[contract(int, range(gt = 0, max = 30000))]
    #[serde(
        rename = "timeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub timeout_ms: ::std::option::Option<u64>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

string_enum!(LaunchLogQueryMode {
    Recent = "recent",
    Errors = "errors",
    Warnings = "warnings",
    SinceCursor = "since_cursor",
    FirstFailure = "first_failure",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(check = "domains::launch_log_query")]
pub struct LaunchLogQuery {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<LaunchLogQueryMode>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "sinceSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub since_seq: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "beforeSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub before_seq: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub contains: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub regex: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0, max = 20))]
    #[serde(
        rename = "contextLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub context_lines: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0, max = 500))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub limit: ::std::option::Option<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PruneLaunchesResponse {
    #[contract(each(starts_with = "launch_"))]
    pub removed: ::std::vec::Vec<::std::string::String>,
}

pub type LaunchStartParams = StartLaunchRequest;
