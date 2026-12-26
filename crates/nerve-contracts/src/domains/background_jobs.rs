#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct BackgroundJobsListParams(
    pub ::serde_json::Map<::std::string::String, ::serde_json::Value>,
);
newtype!(BackgroundJobsListParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

string_enum!(BackgroundJobStatus {
    Idle = "idle",
    Running = "running",
    Failing = "failing",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BackgroundJobRunOutcomeVariant0 {
    pub ok: crate::lit::True,
    pub summary: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BackgroundJobRunOutcomeVariant1 {
    pub ok: crate::lit::False,
    pub error: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "ok")]
pub enum BackgroundJobRunOutcome {
    Variant0(BackgroundJobRunOutcomeVariant0),
    Variant1(BackgroundJobRunOutcomeVariant1),
}
impl ::std::convert::From<BackgroundJobRunOutcomeVariant0> for BackgroundJobRunOutcome {
    fn from(value: BackgroundJobRunOutcomeVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<BackgroundJobRunOutcomeVariant1> for BackgroundJobRunOutcome {
    fn from(value: BackgroundJobRunOutcomeVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BackgroundJobRun {
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(rename = "durationMs")]
    pub duration_ms: u64,
    pub outcome: BackgroundJobRunOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BackgroundJob {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    pub label: ::std::string::String,
    pub description: ::std::string::String,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "intervalMs")]
    pub interval_ms: u64,
    pub status: BackgroundJobStatus,
    #[contract(datetime)]
    #[serde(
        rename = "runningSince",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub running_since: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "lastRun",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_run: ::std::option::Option<BackgroundJobRun>,
    #[contract(datetime)]
    #[serde(
        rename = "nextRun",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub next_run: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct BackgroundJobsListResult {
    pub jobs: ::std::vec::Vec<BackgroundJob>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BackgroundJobsRunNowParams {
    #[contract(len(min = 1))]
    #[serde(rename = "jobId")]
    pub job_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BackgroundJobsRunNowResult {
    pub job: BackgroundJob,
}
