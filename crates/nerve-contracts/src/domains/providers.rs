#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(PiApi {
    OpenaiCompletions = "openai-completions",
    OpenaiResponses = "openai-responses",
    AzureOpenaiResponses = "azure-openai-responses",
    OpenaiCodexResponses = "openai-codex-responses",
    AnthropicMessages = "anthropic-messages",
    BedrockConverseStream = "bedrock-converse-stream",
    GoogleGenerativeAi = "google-generative-ai",
    GoogleVertex = "google-vertex",
    MistralConversations = "mistral-conversations",
    PiMessages = "pi-messages",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ProviderCatalogCustomUpsertParams {
    #[contract(
        len(min = 1, max = 64),
        regex = "^[a-z0-9][a-z0-9-]*$",
        message = "Use lowercase letters, numbers, and dashes (must start with a letter or number)."
    )]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "displayName")]
    pub display_name: ::std::string::String,
    pub api: PiApi,
    #[contract(url)]
    #[serde(rename = "baseUrl")]
    pub base_url: ::std::string::String,
    #[serde(default)]
    pub headers: crate::Record<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub compat:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ModelCostTier {
    #[contract(range(min = 0))]
    #[serde(serialize_with = "crate::num::f64", default = "crate::defaults::d55")]
    pub input: f64,
    #[contract(range(min = 0))]
    #[serde(serialize_with = "crate::num::f64", default = "crate::defaults::d56")]
    pub output: f64,
    #[contract(range(min = 0))]
    #[serde(
        rename = "cacheRead",
        serialize_with = "crate::num::f64",
        default = "crate::defaults::d57"
    )]
    pub cache_read: f64,
    #[contract(range(min = 0))]
    #[serde(
        rename = "cacheWrite",
        serialize_with = "crate::num::f64",
        default = "crate::defaults::d58"
    )]
    pub cache_write: f64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "inputTokensAbove")]
    pub input_tokens_above: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ModelCost {
    #[contract(range(min = 0))]
    #[serde(serialize_with = "crate::num::f64", default = "crate::defaults::d51")]
    pub input: f64,
    #[contract(range(min = 0))]
    #[serde(serialize_with = "crate::num::f64", default = "crate::defaults::d52")]
    pub output: f64,
    #[contract(range(min = 0))]
    #[serde(
        rename = "cacheRead",
        serialize_with = "crate::num::f64",
        default = "crate::defaults::d53"
    )]
    pub cache_read: f64,
    #[contract(range(min = 0))]
    #[serde(
        rename = "cacheWrite",
        serialize_with = "crate::num::f64",
        default = "crate::defaults::d54"
    )]
    pub cache_write: f64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tiers: ::std::option::Option<::std::vec::Vec<ModelCostTier>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ProviderCatalogModelUpsertParams {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub api: ::std::option::Option<PiApi>,
    #[contract(url)]
    #[serde(
        rename = "baseUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_url: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub headers: ::std::option::Option<crate::Record<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub compat:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(rename = "supportedThinkingLevels", default = "crate::defaults::d49")]
    pub supported_thinking_levels: ::std::vec::Vec<ThinkingLevel>,
    #[serde(
        rename = "thinkingLevelMap",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub thinking_level_map:
        ::std::option::Option<crate::Record<::std::option::Option<::std::string::String>>>,
    #[serde(default = "crate::defaults::d50")]
    pub input: ::std::vec::Vec<ModelInput>,
    #[serde(default = "crate::defaults::d59")]
    pub cost: ModelCost,
    #[contract(int, range(min = 0))]
    #[serde(rename = "contextWindow", default = "crate::defaults::d60")]
    pub context_window: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "maxTokens", default = "crate::defaults::d61")]
    pub max_tokens: u64,
    #[serde(
        rename = "samplingParams",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub sampling_params:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ProviderCatalogGetResult {
    #[serde(default = "crate::defaults::d48")]
    pub version: crate::lit::Int<1>,
    #[serde(default)]
    pub providers: ::std::vec::Vec<ProviderCatalogCustomUpsertParams>,
    #[serde(default)]
    pub models: ::std::vec::Vec<ProviderCatalogModelUpsertParams>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PiModelConfig {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub api: ::std::option::Option<PiApi>,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(
        rename = "thinkingLevelMap",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub thinking_level_map:
        ::std::option::Option<crate::Record<::std::option::Option<::std::string::String>>>,
    #[contract(items(min = 1))]
    #[serde(default = "crate::defaults::d90")]
    pub input: ::std::vec::Vec<ModelInput>,
    #[serde(default = "crate::defaults::d91")]
    pub cost: ModelCost,
    #[contract(int, range(min = 0))]
    #[serde(rename = "contextWindow", default = "crate::defaults::d92")]
    pub context_window: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "maxTokens", default = "crate::defaults::d93")]
    pub max_tokens: u64,
    #[serde(
        rename = "samplingParams",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub sampling_params:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub headers: ::std::option::Option<crate::Record<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub compat:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
}

pub type ProviderCatalogCustomUpsertResult = ProviderCatalogGetResult;

pub type ProviderCatalogCustomDeleteResult = ProviderCatalogGetResult;

pub type ProviderCatalogModelUpsertResult = ProviderCatalogGetResult;

pub type ProviderCatalogModelDeleteResult = ProviderCatalogGetResult;
