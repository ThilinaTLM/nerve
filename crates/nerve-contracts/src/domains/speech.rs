#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SpeechSynthesizeRequest {
    #[contract(trim, len(min = 1, max = 20000))]
    pub text: ::std::string::String,
    #[contract(trim, len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub voice: ::std::option::Option<::std::string::String>,
    #[contract(range(min = 0.5, max = 2))]
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub speed: ::std::option::Option<f64>,
}

string_enum!(SpeechStreamHeaderFormat {
    S16le = "s16le",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SpeechStreamHeader {
    #[contract(int, range(gt = 0))]
    #[serde(rename = "sampleRate")]
    pub sample_rate: u64,
    pub channels: crate::lit::Int<1>,
    pub format: SpeechStreamHeaderFormat,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SpeechStreamError {
    pub code: ::std::string::String,
    pub message: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum SpeechEngineSelection {
    #[contract(strict)]
    #[serde(rename = "local")]
    Local {
        #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
        pack: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SpeechSettings {
    pub enabled: bool,
    pub engine: ::std::option::Option<SpeechEngineSelection>,
    #[contract(trim, len(min = 1, max = 64))]
    pub voice: ::std::option::Option<::std::string::String>,
    #[contract(range(min = 0.5, max = 2))]
    #[serde(serialize_with = "crate::num::f64")]
    pub speed: f64,
    #[serde(default = "crate::defaults::d21")]
    pub highlight: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct SpeechSettingsPatch {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub engine: ::std::option::Option<::std::option::Option<SpeechEngineSelection>>,
    #[contract(trim, len(min = 1, max = 64))]
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub voice: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[contract(range(min = 0.5, max = 2))]
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub speed: ::std::option::Option<f64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub highlight: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct SpeechStatusParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(SpeechStatusParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

string_enum!(SpeechEngineState {
    Unavailable = "unavailable",
    NotLoaded = "not_loaded",
    Loading = "loading",
    Ready = "ready",
    Failed = "failed",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SpeechStatusType {
    pub state: SpeechEngineState,
    #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
    #[serde(
        rename = "packId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub pack_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SpeechStatusResult {
    pub status: SpeechStatusType,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct SpeechUnloadParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(SpeechUnloadParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SpeechUnloadResult {
    pub status: SpeechStatusType,
}
