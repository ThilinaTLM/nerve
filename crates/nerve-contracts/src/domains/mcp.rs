#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "scope")]
pub enum McpTarget {
    #[contract(strict)]
    #[serde(rename = "user")]
    User,
    #[contract(strict)]
    #[serde(rename = "project")]
    Project {
        #[contract(len(min = 1))]
        #[serde(rename = "projectId")]
        project_id: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersListParams {
    pub target: McpTarget,
}

string_enum!(McpTransport {
    Stdio = "stdio",
    Http = "http",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct McpServerEntry {
    #[serde(
        rename = "type",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub type_: ::std::option::Option<McpTransport>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub command: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub args: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub env: ::std::option::Option<crate::Record<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cwd: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub url: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub headers: ::std::option::Option<crate::Record<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub timeout: ::std::option::Option<f64>,
}

string_enum!(McpServerState {
    Connected = "connected",
    Idle = "idle",
    Failed = "failed",
    Disabled = "disabled",
    NeedsReview = "needs_review",
    Declined = "declined",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServerRowServer {
    pub name: ::std::string::String,
    pub version: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpSecretStatus {
    #[contract(len(max = 64), regex = "^[A-Za-z0-9_-]+$")]
    pub name: ::std::string::String,
    pub set: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServerRow {
    #[contract(len(max = 64), regex = "^[A-Za-z0-9_-]+$")]
    pub name: ::std::string::String,
    pub scope: Layer,
    pub inherited: bool,
    #[serde(rename = "replacesUser")]
    pub replaces_user: bool,
    pub shadowed: bool,
    pub transport: McpTransport,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    pub entry: McpServerEntry,
    pub state: McpServerState,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
    pub review: TrustState,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub server: ::std::option::Option<McpServerRowServer>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "toolCount",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_count: ::std::option::Option<u64>,
    pub secrets: ::std::vec::Vec<McpSecretStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpFileStatus {
    pub path: ::std::string::String,
    pub exists: bool,
    pub problems: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersListResult {
    pub servers: ::std::vec::Vec<McpServerRow>,
    pub file: McpFileStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersSaveParams {
    pub target: McpTarget,
    #[contract(len(max = 64), regex = "^[A-Za-z0-9_-]+$")]
    pub name: ::std::string::String,
    pub entry: McpServerEntry,
    #[contract(len(max = 64), regex = "^[A-Za-z0-9_-]+$")]
    #[serde(
        rename = "previousName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub previous_name: ::std::option::Option<::std::string::String>,
    #[contract(keys(regex = "^[A-Za-z0-9_-]+$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub secrets: ::std::option::Option<crate::Record<::std::string::String>>,
    #[serde(
        rename = "replaceInvalid",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub replace_invalid: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum McpServersSaveResult {
    #[contract(strict)]
    #[serde(rename = "saved")]
    Saved { server: McpServerRow },
    #[contract(strict)]
    #[serde(rename = "invalid")]
    Invalid {
        problems: ::std::vec::Vec<::std::string::String>,
    },
    #[contract(strict)]
    #[serde(rename = "file_invalid")]
    FileInvalid {
        problems: ::std::vec::Vec<::std::string::String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersRemoveParams {
    pub target: McpTarget,
    #[contract(len(max = 64), regex = "^[A-Za-z0-9_-]+$")]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersRemoveResult {
    pub removed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersTestResultOkServer {
    pub name: ::std::string::String,
    pub version: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersTestResultOkToolsItem {
    pub name: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[serde(rename = "inputSchema")]
    #[serde(serialize_with = "crate::num::js")]
    pub input_schema: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersTestResultOkResourcesItem {
    pub uri: ::std::string::String,
    pub name: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "mimeType",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mime_type: ::std::option::Option<::std::string::String>,
}

string_enum!(McpServersTestResultRefusedState {
    Connected = "connected",
    Idle = "idle",
    Failed = "failed",
    Disabled = "disabled",
    NeedsReview = "needs_review",
    Declined = "declined",
    NotFound = "not_found",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum McpServersTestResult {
    #[contract(strict)]
    #[serde(rename = "ok")]
    Ok {
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        server: ::std::option::Option<McpServersTestResultOkServer>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        instructions: ::std::option::Option<::std::string::String>,
        tools: ::std::vec::Vec<McpServersTestResultOkToolsItem>,
        resources: ::std::vec::Vec<McpServersTestResultOkResourcesItem>,
    },
    #[contract(strict)]
    #[serde(rename = "failed")]
    Failed { error: ::std::string::String },
    #[contract(strict)]
    #[serde(rename = "refused")]
    Refused {
        state: McpServersTestResultRefusedState,
        reason: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpServersDisconnectResult {
    pub disconnected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpGrantSnapshotEnvItem {
    pub name: ::std::string::String,
    pub value: ::std::string::String,
    #[serde(rename = "changesExecution")]
    pub changes_execution: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpGrantSnapshotHeadersItem {
    pub name: ::std::string::String,
    pub value: ::std::string::String,
}

string_enum!(McpReferenceKind {
    Env = "env",
    Secret = "secret",
});

string_enum!(McpReferenceField {
    Command = "command",
    Args = "args",
    Env = "env",
    Cwd = "cwd",
    Url = "url",
    Headers = "headers",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpReference {
    pub kind: McpReferenceKind,
    pub name: ::std::string::String,
    pub field: McpReferenceField,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub key: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpGrantSnapshot {
    pub transport: McpTransport,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub command: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub args: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub url: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cwd: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub env: ::std::option::Option<::std::vec::Vec<McpGrantSnapshotEnvItem>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub headers: ::std::option::Option<::std::vec::Vec<McpGrantSnapshotHeadersItem>>,
    #[serde(
        rename = "inheritsEnvironment",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub inherits_environment: ::std::option::Option<bool>,
    pub references: ::std::vec::Vec<McpReference>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct McpReview {
    #[contract(len(max = 64), regex = "^[A-Za-z0-9_-]+$")]
    pub name: ::std::string::String,
    pub scope: Layer,
    pub status: TrustState,
    pub digest: ::std::string::String,
    pub grants: McpGrantSnapshot,
    pub sends: ::std::vec::Vec<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub notes: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(transparent)]
pub struct McpServersReviewResult(pub ::std::option::Option<McpReview>);
newtype!(McpServersReviewResult, ::std::option::Option<McpReview>);

pub type McpServersTestParams = McpServersRemoveParams;

pub type McpServersDisconnectParams = McpServersRemoveParams;

pub type McpServersReviewParams = McpServersRemoveParams;
