#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ModelSelection {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
}

string_enum!(ThinkingLevel {
    Off = "off",
    Minimal = "minimal",
    Low = "low",
    Medium = "medium",
    High = "high",
    Xhigh = "xhigh",
    Max = "max",
});

string_enum!(ModelInput {
    Text = "text",
    Image = "image",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ModelInfo {
    pub provider: ::std::string::String,
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
    pub name: ::std::string::String,
    pub label: ::std::string::String,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(default = "crate::defaults::d0")]
    pub input: ::std::vec::Vec<ModelInput>,
    #[serde(rename = "supportedThinkingLevels", default = "crate::defaults::d1")]
    pub supported_thinking_levels: ::std::vec::Vec<ThinkingLevel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub faux: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "contextWindow", default = "crate::defaults::d2")]
    pub context_window: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "maxOutputTokens", default = "crate::defaults::d3")]
    pub max_output_tokens: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ContextUsage {
    #[contract(int, range(min = 0))]
    pub tokens: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "contextWindow")]
    pub context_window: u64,
    #[serde(serialize_with = "crate::num::opt")]
    pub percent: ::std::option::Option<f64>,
}
