#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct UsageSubscriptionGetParams(
    pub ::serde_json::Map<::std::string::String, ::serde_json::Value>,
);
newtype!(UsageSubscriptionGetParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

string_enum!(SubscriptionUsageProvider {
    Anthropic = "anthropic",
    OpenaiCodex = "openai-codex",
    GithubCopilot = "github-copilot",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct SubscriptionQuotaOverage {
    pub permitted: bool,
    #[serde(serialize_with = "crate::num::f64")]
    pub used: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct SubscriptionQuota {
    pub id: ::std::string::String,
    pub label: ::std::string::String,
    #[serde(rename = "usedPercent", serialize_with = "crate::num::opt")]
    pub used_percent: ::std::option::Option<f64>,
    #[contract(datetime)]
    #[serde(rename = "resetsAt")]
    pub resets_at: ::std::option::Option<::std::string::String>,
    #[serde(rename = "resetAfterSeconds", serialize_with = "crate::num::opt")]
    pub reset_after_seconds: ::std::option::Option<f64>,
    #[serde(rename = "windowMinutes", serialize_with = "crate::num::opt")]
    pub window_minutes: ::std::option::Option<f64>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt_opt"
    )]
    pub used: ::std::option::Option<::std::option::Option<f64>>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt_opt"
    )]
    pub limit: ::std::option::Option<::std::option::Option<f64>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub unit: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub unlimited: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub exhausted: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub overage: ::std::option::Option<SubscriptionQuotaOverage>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct UsageSubscriptionUpdatedNotice {
    pub provider: SubscriptionUsageProvider,
    pub quotas: ::std::vec::Vec<SubscriptionQuota>,
    #[serde(
        rename = "planType",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub plan_type: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct UsageSubscriptionGetResult {
    pub usage: ::std::vec::Vec<UsageSubscriptionUpdatedNotice>,
}

pub type UsageSubscriptionUpdatedNoticeProvider = SubscriptionUsageProvider;

pub type UsageSubscriptionUpdatedNoticeQuotasItem = SubscriptionQuota;
