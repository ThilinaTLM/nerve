#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(DaemonCrashReportSource {
    Orchestrator = "orchestrator",
    Desktop = "desktop",
    Web = "web",
    Cli = "cli",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DaemonCrashReportError {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stack: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cause: ::std::option::Option<::std::string::String>,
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
    pub source: DaemonCrashReportSource,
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
    pub error: ::std::option::Option<DaemonCrashReportError>,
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
