#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ToolCallGetDetailsParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum ToolCallGetDetailsResultAgentProjectionItem {
    #[serde(rename = "text")]
    Text {
        text: ::std::string::String,
        #[serde(
            rename = "textSignature",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        text_signature: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "image")]
    Image {
        #[serde(rename = "assetId")]
        asset_id: ::std::string::String,
        #[serde(rename = "mimeType")]
        mime_type: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ToolCallGetDetailsResult {
    #[serde(rename = "agentProjection")]
    pub agent_projection: ::std::vec::Vec<ToolCallGetDetailsResultAgentProjectionItem>,
    pub result: StoredToolResult,
}
