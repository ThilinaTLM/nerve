#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct TranscriptionStatusParams(
    pub ::serde_json::Map<::std::string::String, ::serde_json::Value>,
);
newtype!(TranscriptionStatusParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DictationStateVariant0 {
    pub ready: crate::lit::True,
    pub model: TranscriptionModelSelection,
}

string_enum!(DictationNotReadyReason {
    Off = "off",
    ChatgptNotConnected = "chatgpt_not_connected",
    ModelNotInstalled = "model_not_installed",
    ModelDownloading = "model_downloading",
    UnsupportedPlatform = "unsupported_platform",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DictationStateVariant1 {
    pub ready: crate::lit::False,
    pub reason: DictationNotReadyReason,
    pub model: TranscriptionModelSelection,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "ready")]
pub enum DictationState {
    Variant0(DictationStateVariant0),
    Variant1(DictationStateVariant1),
}
impl ::std::convert::From<DictationStateVariant0> for DictationState {
    fn from(value: DictationStateVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<DictationStateVariant1> for DictationState {
    fn from(value: DictationStateVariant1) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(TranscriptionEngineState {
    Idle = "idle",
    Loading = "loading",
    Ready = "ready",
    Failed = "failed",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct TranscriptionEngineStatus {
    pub state: TranscriptionEngineState,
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
#[contract(strict)]
pub struct TranscriptionStatusResult {
    pub dictation: DictationState,
    pub engine: TranscriptionEngineStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct TranscriptionUnloadParams(
    pub ::serde_json::Map<::std::string::String, ::serde_json::Value>,
);
newtype!(TranscriptionUnloadParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AudioTranscriptionResponse {
    pub text: ::std::string::String,
}

pub type TranscriptionUnloadResult = TranscriptionStatusResult;
