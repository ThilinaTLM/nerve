#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(ApplicationLogLevel {
    Debug = "debug",
    Info = "info",
    Warn = "warn",
    Error = "error",
});

string_enum!(ApplicationLogSource {
    Orchestrator = "orchestrator",
    Desktop = "desktop",
    Web = "web",
    Cli = "cli",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationLogPruneRequest {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub level: ::std::option::Option<ApplicationLogLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub source: ::std::option::Option<ApplicationLogSource>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub component: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub contains: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "requestId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub request_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "conv_")]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "agent_")]
    #[serde(
        rename = "agentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "run_")]
    #[serde(
        rename = "runId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub run_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "tool_")]
    #[serde(
        rename = "toolCallId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_call_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "launch_")]
    #[serde(
        rename = "launchId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub launch_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationLogPruneResponse {
    #[contract(int, range(min = 0))]
    pub pruned: u64,
    #[contract(int, range(min = 0))]
    pub remaining: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationLogError {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stack: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cause: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationLogRecord {
    #[contract(int, range(gt = 0))]
    pub seq: u64,
    #[contract(starts_with = "log_")]
    pub id: ::std::string::String,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub level: ApplicationLogLevel,
    pub source: ApplicationLogSource,
    #[contract(len(min = 1))]
    pub component: ::std::string::String,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    #[serde(
        rename = "requestId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub request_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "conv_")]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "agent_")]
    #[serde(
        rename = "agentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "run_")]
    #[serde(
        rename = "runId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub run_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "tool_")]
    #[serde(
        rename = "toolCallId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_call_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "launch_")]
    #[serde(
        rename = "launchId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub launch_id: ::std::option::Option<::std::string::String>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "durationMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub duration_ms: ::std::option::Option<f64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub context:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<ApplicationLogError>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationLogQueryResponse {
    pub logs: ::std::vec::Vec<ApplicationLogRecord>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "nextCursor")]
    pub next_cursor: u64,
    #[serde(rename = "hasMoreBefore")]
    pub has_more_before: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(check = "domains::application_log_query")]
pub struct ApplicationLogQuery {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub level: ::std::option::Option<ApplicationLogLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub source: ::std::option::Option<ApplicationLogSource>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub component: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub contains: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "sinceSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub since_seq: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "beforeSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub before_seq: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0, max = 500))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub limit: ::std::option::Option<u64>,
    #[serde(
        rename = "requestId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub request_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "conv_")]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "agent_")]
    #[serde(
        rename = "agentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "run_")]
    #[serde(
        rename = "runId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub run_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "tool_")]
    #[serde(
        rename = "toolCallId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_call_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "launch_")]
    #[serde(
        rename = "launchId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub launch_id: ::std::option::Option<::std::string::String>,
}

string_enum!(ClientApplicationLogRequestLogsItemSource {
    Desktop = "desktop",
    Web = "web",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ClientApplicationLogRequestLogsItem {
    pub level: ApplicationLogLevel,
    #[contract(len(min = 1))]
    pub component: ::std::string::String,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    #[serde(
        rename = "requestId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub request_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "conv_")]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "agent_")]
    #[serde(
        rename = "agentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "run_")]
    #[serde(
        rename = "runId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub run_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "tool_")]
    #[serde(
        rename = "toolCallId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_call_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "launch_")]
    #[serde(
        rename = "launchId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub launch_id: ::std::option::Option<::std::string::String>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "durationMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub duration_ms: ::std::option::Option<f64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub context:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<ApplicationLogError>,
    #[contract(datetime)]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub ts: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub source: ::std::option::Option<ClientApplicationLogRequestLogsItemSource>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct ClientApplicationLogRequest {
    #[contract(items(min = 1, max = 50))]
    pub logs: ::std::vec::Vec<ClientApplicationLogRequestLogsItem>,
}

string_enum!(DaemonCrashReportKind {
    UncaughtException = "uncaughtException",
    UnhandledRejection = "unhandledRejection",
    ChildExit = "childExit",
    HealthFailure = "healthFailure",
    StartupExit = "startupExit",
    StartupTimeout = "startupTimeout",
    StartupError = "startupError",
    PreviousUncleanExit = "previousUncleanExit",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DaemonCrashReportRuntime {
    pub node: ::std::string::String,
    pub platform: ::std::string::String,
    pub arch: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct DaemonCrashReport {
    #[contract(starts_with = "crash_")]
    pub id: ::std::string::String,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub source: ApplicationLogSource,
    pub kind: DaemonCrashReportKind,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pid: ::std::option::Option<u64>,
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
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "uptimeMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub uptime_ms: ::std::option::Option<u64>,
    #[serde(
        rename = "dataDir",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub data_dir: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<ApplicationLogError>,
    #[serde(
        rename = "outputTail",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub output_tail: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub context:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub runtime: ::std::option::Option<DaemonCrashReportRuntime>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ManagerLogTailQuery {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub level: ::std::option::Option<ApplicationLogLevel>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub contains: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "sinceSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub since_seq: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0, max = 1000))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub limit: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct ManagerLogTailRecord {
    #[contract(int, range(min = 0))]
    pub seq: u64,
    #[contract(datetime)]
    pub ts: ::std::string::String,
    pub level: ApplicationLogLevel,
    pub message: ::std::string::String,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ManagerLogTailResponse {
    pub logs: ::std::vec::Vec<ManagerLogTailRecord>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "nextCursor")]
    pub next_cursor: u64,
    #[contract(int, range(min = 0))]
    pub dropped: u64,
}

pub type ApplicationLogPruneParams = ApplicationLogPruneRequest;

pub type ApplicationLogPruneResult = ApplicationLogPruneResponse;
