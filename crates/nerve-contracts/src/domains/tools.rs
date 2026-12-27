#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct QuickScriptOperation {
    pub operation: ::std::string::String,
    pub targets: ::std::vec::Vec<::std::string::String>,
    #[serde(rename = "targetsKnown")]
    pub targets_known: bool,
    #[contract(int, range(gt = 0))]
    pub count: u64,
}

string_enum!(AgentResultProfileId {
    SourceText = "source_text",
    ProcessOutput = "process_output",
    ScriptOutput = "script_output",
    SearchMatches = "search_matches",
    FileListing = "file_listing",
    SearchSummaries = "search_summaries",
    NetworkProse = "network_prose",
    ResourceDetail = "resource_detail",
    MutationAcknowledgement = "mutation_acknowledgement",
    LifecycleState = "lifecycle_state",
    DelegationReport = "delegation_report",
    PrimaryFileResult = "primary_file_result",
    HumanResponse = "human_response",
    VisionExplanation = "vision_explanation",
    TerminalOutcome = "terminal_outcome",
    ConservativeFallback = "conservative_fallback",
});

string_enum!(AgentResultStrategyId {
    Unchanged = "unchanged",
    Head = "head",
    Tail = "tail",
    HeadTail = "head_tail",
    ItemAware = "item_aware",
    ContinuationAware = "continuation_aware",
    ArtifactIndex = "artifact_index",
    TerminalOutcome = "terminal_outcome",
});

string_enum!(AgentProjectionSnapshotRecovery {
    None = "none",
    Artifact = "artifact",
    CompletePayload = "complete_payload",
});

string_enum!(ToolArtifactRole {
    PrimaryResult = "primary_result",
    SupportingData = "supporting_data",
    OverflowRecovery = "overflow_recovery",
});

string_enum!(ProjectionCountKind {
    Line = "line",
    Byte = "byte",
    Item = "item",
    Event = "event",
    Task = "task",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectionCount {
    pub kind: ProjectionCountKind,
    #[contract(int, range(min = 0))]
    pub original: u64,
    #[contract(int, range(min = 0))]
    pub displayed: u64,
    #[contract(int, range(min = 0))]
    pub omitted: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ExactContinuationCursorValue {
    Variant0(::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
}
impl ::std::convert::From<::std::string::String> for ExactContinuationCursorValue {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ExactContinuationCursorValue {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(ExactContinuationCursorDirection {
    Before = "before",
    After = "after",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum ExactContinuation {
    #[serde(rename = "line")]
    Line {
        #[contract(int, range(min = 0))]
        #[serde(rename = "nextOffset")]
        next_offset: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "displayedStart")]
        displayed_start: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "displayedEnd")]
        displayed_end: u64,
        #[contract(int, range(min = 0))]
        total: u64,
    },
    #[serde(rename = "byte")]
    Byte {
        #[contract(int, range(min = 0))]
        #[serde(rename = "nextByteOffset")]
        next_byte_offset: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "displayedStart")]
        displayed_start: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "displayedEnd")]
        displayed_end: u64,
        #[contract(int, range(min = 0))]
        total: u64,
    },
    #[serde(rename = "cursor")]
    Cursor {
        #[contract(len(min = 1))]
        #[serde(rename = "cursorName")]
        cursor_name: ::std::string::String,
        value: ExactContinuationCursorValue,
        direction: ExactContinuationCursorDirection,
    },
    #[serde(rename = "page_token")]
    PageToken {
        #[contract(len(min = 1))]
        parameter: ::std::string::String,
        value: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentProjectionSnapshot {
    pub version: crate::lit::Int<1>,
    pub profile: AgentResultProfileId,
    pub strategy: AgentResultStrategyId,
    #[serde(rename = "terminalOutcomePrecedence")]
    pub terminal_outcome_precedence: bool,
    #[serde(rename = "fastPath")]
    pub fast_path: bool,
    pub recovery: AgentProjectionSnapshotRecovery,
    #[serde(rename = "artifactRoles")]
    pub artifact_roles: ::std::vec::Vec<ToolArtifactRole>,
    pub counts: ::std::vec::Vec<ProjectionCount>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "originalTextBytes")]
    pub original_text_bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "displayedTextBytes")]
    pub displayed_text_bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "originalTextLines")]
    pub original_text_lines: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "displayedTextLines")]
    pub displayed_text_lines: u64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub continuation: ::std::option::Option<::std::vec::Vec<ExactContinuation>>,
}

string_enum!(FileEntryKind {
    File = "file",
    Directory = "directory",
    Other = "other",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FileEntry {
    pub path: ::std::string::String,
    pub kind: FileEntryKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct GrepMatch {
    pub path: ::std::string::String,
    #[serde(serialize_with = "crate::num::f64")]
    pub line: f64,
    pub text: ::std::string::String,
}

string_enum!(TextLimitDirection {
    Head = "head",
    Tail = "tail",
    Line = "line",
    HeadTail = "head_tail",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct TextLimitSnapshot {
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub direction: ::std::option::Option<TextLimitDirection>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "truncatedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub truncated_lines: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_bytes: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_lines: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxLineChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_line_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "partialLine",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub partial_line: ::std::option::Option<bool>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct ToolOutputLimitsStorage {
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub direction: ::std::option::Option<TextLimitDirection>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "truncatedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub truncated_lines: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_bytes: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_lines: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxLineChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_line_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "partialLine",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub partial_line: ::std::option::Option<bool>,
    #[serde(
        rename = "rawResultPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub raw_result_path: ::std::option::Option<::std::string::String>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(ToolOutputLimitsModelContentKind {
    ContentBlocks = "content_blocks",
    FormattedText = "formatted_text",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct ToolOutputLimitsModel {
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub direction: ::std::option::Option<TextLimitDirection>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "originalLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "truncatedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub truncated_lines: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_bytes: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_lines: ::std::option::Option<f64>,
    #[contract(range(gt = 0))]
    #[serde(
        rename = "maxLineChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_line_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "partialLine",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub partial_line: ::std::option::Option<bool>,
    #[serde(
        rename = "contentKind",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub content_kind: ::std::option::Option<ToolOutputLimitsModelContentKind>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(LiveOutputLimitDirection {
    Tail = "tail",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct LiveOutputLimit {
    pub capped: bool,
    pub direction: LiveOutputLimitDirection,
    #[contract(range(gt = 0))]
    #[serde(rename = "maxChars", serialize_with = "crate::num::f64")]
    pub max_chars: f64,
    #[contract(range(gt = 0))]
    #[serde(rename = "maxChunks", serialize_with = "crate::num::f64")]
    pub max_chunks: f64,
    #[contract(range(min = 0))]
    #[serde(
        rename = "totalChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub total_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "totalLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub total_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "displayedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_lines: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "omittedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_lines: ::std::option::Option<f64>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(ToolArtifactClaimRole {
    PrimaryResult = "primary_result",
    SupportingData = "supporting_data",
    OverflowRecovery = "overflow_recovery",
});

string_enum!(ToolArtifactClaimFormatKind {
    Markdown = "markdown",
    Text = "text",
    Json = "json",
    Jsonl = "jsonl",
    Image = "image",
    Binary = "binary",
    DirectoryManifest = "directory_manifest",
});

string_enum!(ToolArtifactClaimFormatEncoding {
    Utf8 = "utf-8",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ToolArtifactClaimFormat {
    pub kind: ToolArtifactClaimFormatKind,
    #[contract(len(min = 1))]
    #[serde(rename = "mediaType")]
    pub media_type: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub encoding: ::std::option::Option<ToolArtifactClaimFormatEncoding>,
}

string_enum!(ToolArtifactClaimRecommendedToolsItem {
    Read = "read",
    Grep = "grep",
    ExplainImage = "explain_image",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "tools::artifact_claim")]
pub struct ToolArtifactClaim {
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub id: ::std::option::Option<::std::string::String>,
    pub role: ToolArtifactClaimRole,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "logicalPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub logical_path: ::std::option::Option<::std::string::String>,
    pub format: ToolArtifactClaimFormat,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bytes: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub lines: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub items: ::std::option::Option<u64>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "itemKind",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub item_kind: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    pub label: ::std::string::String,
    #[contract(items(max = 3))]
    #[serde(rename = "recommendedTools")]
    pub recommended_tools: ::std::vec::Vec<ToolArtifactClaimRecommendedToolsItem>,
}

string_enum!(ToolOutputArtifactKind {
    FullOutput = "full_output",
    RawResult = "raw_result",
    FetchedContent = "fetched_content",
    Transcript = "transcript",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct ToolOutputArtifact {
    pub kind: ToolOutputArtifactKind,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(range(min = 0))]
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub bytes: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub chars: ::std::option::Option<f64>,
    #[contract(range(min = 0))]
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub lines: ::std::option::Option<f64>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ToolOutputLimitsArtifactsItem {
    Variant0(ToolArtifactClaim),
    Variant1(ToolOutputArtifact),
}
impl ::std::convert::From<ToolArtifactClaim> for ToolOutputLimitsArtifactsItem {
    fn from(value: ToolArtifactClaim) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ToolOutputArtifact> for ToolOutputLimitsArtifactsItem {
    fn from(value: ToolOutputArtifact) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct ToolOutputLimitsContinuation {
    #[serde(
        rename = "nextOffset",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub next_offset: ::std::option::Option<f64>,
    #[serde(
        rename = "nextByteOffset",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub next_byte_offset: ::std::option::Option<f64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub hint: ::std::option::Option<::std::string::String>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct ToolOutputLimits {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub execution: ::std::option::Option<TextLimitSnapshot>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub storage: ::std::option::Option<ToolOutputLimitsStorage>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ToolOutputLimitsModel>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub live: ::std::option::Option<LiveOutputLimit>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub artifacts: ::std::option::Option<::std::vec::Vec<ToolOutputLimitsArtifactsItem>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub continuation: ::std::option::Option<ToolOutputLimitsContinuation>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(TruncationDetailsDirection {
    Head = "head",
    Tail = "tail",
    Line = "line",
    HeadTail = "head_tail",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct TruncationDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub truncated: ::std::option::Option<bool>,
    #[serde(
        rename = "omittedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_lines: ::std::option::Option<f64>,
    #[serde(
        rename = "omittedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "omittedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_bytes: ::std::option::Option<f64>,
    #[serde(
        rename = "truncatedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub truncated_lines: ::std::option::Option<f64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub direction: ::std::option::Option<TruncationDetailsDirection>,
    #[serde(
        rename = "partialLine",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub partial_line: ::std::option::Option<bool>,
    #[serde(
        rename = "nextOffset",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub next_offset: ::std::option::Option<f64>,
    #[serde(
        rename = "nextByteOffset",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub next_byte_offset: ::std::option::Option<f64>,
    #[serde(
        rename = "maxLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_lines: ::std::option::Option<f64>,
    #[serde(
        rename = "maxBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_bytes: ::std::option::Option<f64>,
    #[serde(
        rename = "originalChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub original_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "displayedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "maxLineChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_line_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "byteOffset",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub byte_offset: ::std::option::Option<f64>,
    #[serde(
        rename = "byteLimit",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub byte_limit: ::std::option::Option<f64>,
    #[serde(
        rename = "rawResultPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub raw_result_path: ::std::option::Option<::std::string::String>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(BashExecutionDispositionBackgroundedTerminalUpdate {
    Automatic = "automatic",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "disposition")]
pub enum BashExecutionDisposition {
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "backgrounded")]
    Backgrounded {
        #[contract(starts_with = "task_")]
        #[serde(rename = "taskId")]
        task_id: ::std::string::String,
        status: LaunchStatus,
        #[contract(range(min = 0))]
        #[serde(rename = "elapsedMs", serialize_with = "crate::num::f64")]
        elapsed_ms: f64,
        #[serde(rename = "terminalUpdate")]
        terminal_update: BashExecutionDispositionBackgroundedTerminalUpdate,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct BashResultDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub truncation: ::std::option::Option<TruncationDetails>,
    #[serde(
        rename = "fullOutputPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub full_output_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "rawResultPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub raw_result_path: ::std::option::Option<::std::string::String>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub signal: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub execution: ::std::option::Option<BashExecutionDisposition>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(PythonResultDetailsInputMode {
    Inline = "inline",
    File = "file",
});

string_enum!(ProcessStreamResultDetailsDirection {
    Head = "head",
    Tail = "tail",
    Line = "line",
    HeadTail = "head_tail",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct ProcessStreamResultDetails {
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub bytes: ::std::option::Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub lines: ::std::option::Option<f64>,
    #[serde(
        rename = "displayedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_bytes: ::std::option::Option<f64>,
    #[serde(
        rename = "displayedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub displayed_lines: ::std::option::Option<f64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub truncated: ::std::option::Option<bool>,
    #[serde(
        rename = "omittedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_lines: ::std::option::Option<f64>,
    #[serde(
        rename = "omittedChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "omittedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub omitted_bytes: ::std::option::Option<f64>,
    #[serde(
        rename = "truncatedLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub truncated_lines: ::std::option::Option<f64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub direction: ::std::option::Option<ProcessStreamResultDetailsDirection>,
    #[serde(
        rename = "maxLineChars",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub max_line_chars: ::std::option::Option<f64>,
    #[serde(
        rename = "savedTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub saved_to: ::std::option::Option<::std::string::String>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct ProcessStreamsResultDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stdout: ::std::option::Option<ProcessStreamResultDetails>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stderr: ::std::option::Option<ProcessStreamResultDetails>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub combined: ::std::option::Option<ProcessStreamResultDetails>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct PythonArtifactResultDetails {
    pub path: ::std::string::String,
    #[contract(range(min = 0))]
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub size: ::std::option::Option<f64>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct PythonResultDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub truncation: ::std::option::Option<TruncationDetails>,
    #[serde(
        rename = "fullOutputPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub full_output_path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "rawResultPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub raw_result_path: ::std::option::Option<::std::string::String>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub signal: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub executable: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub version: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "timeoutSeconds",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub timeout_seconds: ::std::option::Option<f64>,
    #[serde(
        rename = "durationMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub duration_ms: ::std::option::Option<f64>,
    #[serde(
        rename = "timedOut",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub timed_out: ::std::option::Option<bool>,
    #[serde(
        rename = "timeoutKilled",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub timeout_killed: ::std::option::Option<bool>,
    #[serde(
        rename = "allowNetwork",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub allow_network: ::std::option::Option<bool>,
    #[serde(
        rename = "allowFileWrite",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub allow_file_write: ::std::option::Option<bool>,
    #[serde(
        rename = "inputMode",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub input_mode: ::std::option::Option<PythonResultDetailsInputMode>,
    #[serde(
        rename = "scriptPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub script_path: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub streams: ::std::option::Option<ProcessStreamsResultDetails>,
    #[serde(
        rename = "artifactDir",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub artifact_dir: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub artifacts: ::std::option::Option<::std::vec::Vec<PythonArtifactResultDetails>>,
    #[serde(
        rename = "envKeys",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub env_keys: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(EditOperationResultType {
    ReplaceText = "replace_text",
    InsertText = "insert_text",
    ReplaceLines = "replace_lines",
    InsertLines = "insert_lines",
    ApplyPatch = "apply_patch",
});

string_enum!(EditOperationResultSource {
    Replacements = "replacements",
    Insertions = "insertions",
    LineReplacements = "lineReplacements",
    LineInsertions = "lineInsertions",
    Patch = "patch",
    Edits = "edits",
});

string_enum!(EditOperationResultStatus {
    Applied = "applied",
    Failed = "failed",
    NotApplied = "not_applied",
});

string_enum!(EditOperationResultMatchMode {
    Exact = "exact",
    Trimmed = "trimmed",
    Whitespace = "whitespace",
});

string_enum!(EditOperationResultMatchedBy {
    Unique = "unique",
    Occurrence = "occurrence",
    LineRange = "line_range",
    LineInsert = "line_insert",
    Patch = "patch",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct EditOperationResult {
    #[contract(int, range(min = 0))]
    pub index: u64,
    #[serde(rename = "type")]
    pub type_: EditOperationResultType,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub source: ::std::option::Option<EditOperationResultSource>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "sourceIndex",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub source_index: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub status: ::std::option::Option<EditOperationResultStatus>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "matchMode",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub match_mode: ::std::option::Option<EditOperationResultMatchMode>,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub occurrence: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "matchCount",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub match_count: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "startLine",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub start_line: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "endLine",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub end_line: ::std::option::Option<u64>,
    #[serde(
        rename = "matchedBy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub matched_by: ::std::option::Option<EditOperationResultMatchedBy>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct EditOperationResultDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub diff: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "firstChangedLine",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub first_changed_line: ::std::option::Option<f64>,
    #[serde(
        rename = "lineEnding",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[contract(literals("\n", "\r\n", "\r", "mixed"))]
    #[contract(literals("\n", "\r\n"))]
    pub line_ending: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bom: ::std::option::Option<bool>,
    #[serde(
        rename = "dryRun",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub dry_run: ::std::option::Option<bool>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "appliedCount",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub applied_count: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "operationCount")]
    pub operation_count: u64,
    pub operations: ::std::vec::Vec<EditOperationResult>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(WriteResultDetailsOutcome {
    Created = "created",
    Overwritten = "overwritten",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct WriteResultDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub outcome: ::std::option::Option<WriteResultDetailsOutcome>,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bytes: ::std::option::Option<u64>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct GrepResultDetails {
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "totalMatches",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub total_matches: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "totalFiles",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub total_files: ::std::option::Option<u64>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct FindResultDetails {
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "totalEntries",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub total_entries: ::std::option::Option<u64>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct WebFetchResultDetails {
    pub url: ::std::string::String,
    #[serde(serialize_with = "crate::num::f64")]
    pub status: f64,
    #[serde(rename = "contentType")]
    pub content_type: ::std::string::String,
    #[serde(serialize_with = "crate::num::f64")]
    pub size: f64,
    #[serde(
        rename = "savedTo",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub saved_to: ::std::option::Option<::std::string::String>,
    pub converted: bool,
}

string_enum!(QuickScriptResultDetailsStatus {
    Completed = "completed",
    Failed = "failed",
    TimedOut = "timed_out",
    Cancelled = "cancelled",
    MemoryLimit = "memory_limit",
});

string_enum!(QuickScriptHostCallOutcome {
    Completed = "completed",
    Failed = "failed",
    Denied = "denied",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct QuickScriptHostCallEdit {
    #[contract(int, range(min = 0))]
    pub files: u64,
    #[contract(int, range(min = 0))]
    pub added: u64,
    #[contract(int, range(min = 0))]
    pub removed: u64,
    pub diff: ::std::string::String,
    #[serde(
        rename = "diffFile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub diff_file: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "dryRun",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub dry_run: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct QuickScriptHostCall {
    pub method: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub targets: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(
        rename = "authorizedAs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub authorized_as: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub summary: ::std::option::Option<::std::string::String>,
    pub outcome: QuickScriptHostCallOutcome,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
    #[contract(range(min = 0))]
    #[serde(rename = "durationMs", serialize_with = "crate::num::f64")]
    pub duration_ms: f64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub edit: ::std::option::Option<QuickScriptHostCallEdit>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct QuickScriptArtifact {
    pub handle: ::std::string::String,
    pub path: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub bytes: u64,
    #[serde(rename = "mediaType")]
    pub media_type: ::std::string::String,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub width: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub height: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct QuickScriptResultDetails {
    pub status: QuickScriptResultDetailsStatus,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
    #[contract(range(min = 0))]
    #[serde(rename = "durationMs", serialize_with = "crate::num::f64")]
    pub duration_ms: f64,
    #[contract(range(min = 0))]
    #[serde(
        rename = "memoryUsedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub memory_used_bytes: ::std::option::Option<f64>,
    #[serde(
        rename = "outputTruncated",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub output_truncated: ::std::option::Option<bool>,
    #[serde(rename = "hostCalls")]
    pub host_calls: ::std::vec::Vec<QuickScriptHostCall>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub artifacts: ::std::option::Option<::std::vec::Vec<QuickScriptArtifact>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub created: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(ToolGroupName {
    Subagents = "subagents",
    FileInspection = "fileInspection",
    FileEditing = "fileEditing",
    Shell = "shell",
    Python = "python",
    Web = "web",
    QuickScript = "quickScript",
    Extension = "extension",
    Input = "input",
    Process = "process",
    PlanMode = "planMode",
});

string_enum!(ToolExecutionKind {
    Local = "local",
    Host = "host",
});

string_enum!(ToolTrait {
    WriteCapable = "write_capable",
    ReadOnlyNetwork = "read_only_network",
    LongRunning = "long_running",
    Credentialed = "credentialed",
    Suspending = "suspending",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ToolDescriptorPermission {
    #[serde(rename = "ruleKind")]
    pub rule_kind: PermissionRuleKind,
    #[serde(rename = "durableAllow")]
    pub durable_allow: DurablePermission,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ToolDescriptor {
    #[contract(check = "tools::tool_name")]
    #[serde(serialize_with = "crate::num::js")]
    pub name: ::serde_json::Value,
    pub kind: ToolKind,
    #[contract(items(min = 1), each(trim, len(min = 1, max = 128)))]
    pub groups: ::std::vec::Vec<::std::string::String>,
    #[serde(rename = "baseRisk")]
    pub base_risk: StaticToolRisk,
    #[contract(each(trim, len(min = 1, max = 128)))]
    #[serde(rename = "primaryArguments")]
    pub primary_arguments: ::std::vec::Vec<::std::string::String>,
    #[contract(items(min = 1))]
    #[serde(rename = "targetKinds")]
    pub target_kinds: ::std::vec::Vec<PermissionTargetKind>,
    #[serde(rename = "argumentSensitive", default)]
    pub argument_sensitive: bool,
    pub description: ::std::string::String,
    pub group: ToolGroupName,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub extension: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub view: ::std::option::Option<ExtensionToolView>,
    #[serde(rename = "executionKind")]
    pub execution_kind: ToolExecutionKind,
    pub traits: ::std::vec::Vec<ToolTrait>,
    pub permission: ToolDescriptorPermission,
}

string_enum!(QuickScriptLiveCallFinishedOutcome {
    Completed = "completed",
    Failed = "failed",
    Denied = "denied",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "phase")]
pub enum QuickScriptLiveCall {
    #[serde(rename = "started")]
    Started {
        #[contract(int, range(min = 0))]
        seq: u64,
        method: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        summary: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "finished")]
    Finished {
        #[contract(int, range(min = 0))]
        seq: u64,
        method: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        summary: ::std::option::Option<::std::string::String>,
        outcome: QuickScriptLiveCallFinishedOutcome,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        error: ::std::option::Option<::std::string::String>,
        #[contract(range(min = 0))]
        #[serde(rename = "durationMs", serialize_with = "crate::num::f64")]
        duration_ms: f64,
    },
}

string_enum!(CoreToolName {
    Read = "read",
    Bash = "bash",
    PythonExec = "python_exec",
    Edit = "edit",
    Write = "write",
    Grep = "grep",
    Find = "find",
    Ls = "ls",
    AskUser = "ask_user",
    WebFetch = "web_fetch",
    QuickScript = "quick_script",
});

string_enum!(OrchestrationToolName {
    SubagentPrompt = "subagent_prompt",
    SubagentStatus = "subagent_status",
    SubagentStop = "subagent_stop",
    AsyncBash = "async_bash",
    PlanPresent = "plan_present",
});

string_enum!(ToolCallStatus {
    Committed = "committed",
    Waiting = "waiting",
    Running = "running",
    Completed = "completed",
    Denied = "denied",
    Failed = "failed",
    Cancelled = "cancelled",
});

string_enum!(ToolName {
    Read = "read",
    Bash = "bash",
    PythonExec = "python_exec",
    Edit = "edit",
    Write = "write",
    Grep = "grep",
    Find = "find",
    Ls = "ls",
    AskUser = "ask_user",
    WebFetch = "web_fetch",
    QuickScript = "quick_script",
    SubagentPrompt = "subagent_prompt",
    SubagentStatus = "subagent_status",
    SubagentStop = "subagent_stop",
    AsyncBash = "async_bash",
    PlanPresent = "plan_present",
});

string_enum!(ToolPhase {
    Drafting = "drafting",
    Drafted = "drafted",
    Executing = "executing",
    Completed = "completed",
    Failed = "failed",
    Denied = "denied",
    Cancelled = "cancelled",
    Interrupted = "interrupted",
});

string_enum!(UserConfigurableToolName {
    PlanPresent = "plan_present",
    SubagentPrompt = "subagent_prompt",
    SubagentStatus = "subagent_status",
    SubagentStop = "subagent_stop",
    WebSearch = "web_search",
    WebFetch = "web_fetch",
    PythonExec = "python_exec",
});

string_enum!(SubagentState {
    Idle = "idle",
    Running = "running",
    Stopping = "stopping",
});

string_enum!(SubagentOutcome {
    Completed = "completed",
    Cancelled = "cancelled",
    Failed = "failed",
    Interrupted = "interrupted",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SubagentTeammatePreview {
    #[serde(
        rename = "agentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_id: ::std::option::Option<::std::string::String>,
    pub name: ::std::string::String,
    pub state: SubagentState,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub outcome: ::std::option::Option<SubagentOutcome>,
    #[serde(
        rename = "runId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub run_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SubagentPromptToolResultPreview {
    pub teammate: SubagentTeammatePreview,
    #[serde(rename = "runId")]
    pub run_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SubagentStatusToolResultPreviewResponse {
    pub text: ::std::string::String,
    pub complete: bool,
    #[serde(rename = "runId")]
    pub run_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SubagentStatusToolResultPreview {
    pub teammate: SubagentTeammatePreview,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub response: ::std::option::Option<SubagentStatusToolResultPreviewResponse>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SubagentTeammateToolResultPreview {
    pub teammate: SubagentTeammatePreview,
}

string_enum!(SubagentToolName {
    SubagentPrompt = "subagent_prompt",
    SubagentStatus = "subagent_status",
    SubagentStop = "subagent_stop",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum AgentPreviewBlock {
    #[serde(rename = "text")]
    Text { text: ::std::string::String },
    #[serde(rename = "image")]
    Image {
        #[contract(len(min = 1))]
        #[serde(rename = "mimeType")]
        mime_type: ::std::string::String,
        #[contract(int, range(min = 0), safe)]
        #[serde(rename = "byteLength")]
        byte_length: u64,
        #[contract(regex = "^[a-f0-9]{64}$")]
        digest: ::std::string::String,
        #[contract(int, range(min = 0), safe)]
        #[serde(rename = "resultContentBlockIndex")]
        result_content_block_index: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AgentPreviewSnapshot {
    pub version: crate::lit::Int<1>,
    #[contract(items(max = 256))]
    pub blocks: ::std::vec::Vec<AgentPreviewBlock>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum ToolArtifactAccess {
    #[contract(strict)]
    #[serde(rename = "agent_file")]
    AgentFile {
        #[contract(len(min = 1))]
        path: ::std::string::String,
    },
    #[contract(strict)]
    #[serde(rename = "managed_reference")]
    ManagedReference {
        #[contract(len(min = 1))]
        #[serde(rename = "logicalPath")]
        logical_path: ::std::string::String,
    },
    #[contract(strict)]
    #[serde(rename = "metadata_only")]
    MetadataOnly {
        #[contract(len(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        location: ::std::option::Option<::std::string::String>,
    },
}

string_enum!(ToolArtifactFormatKind {
    Markdown = "markdown",
    Text = "text",
    Json = "json",
    Jsonl = "jsonl",
    Image = "image",
    Binary = "binary",
    DirectoryManifest = "directory_manifest",
});

string_enum!(ToolArtifactFormatEncoding {
    Utf8 = "utf-8",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ToolArtifactFormat {
    pub kind: ToolArtifactFormatKind,
    #[contract(len(min = 1))]
    #[serde(rename = "mediaType")]
    pub media_type: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub encoding: ::std::option::Option<ToolArtifactFormatEncoding>,
}

string_enum!(ValidatedToolArtifactAvailability {
    Available = "available",
    Unavailable = "unavailable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ValidatedToolArtifactSize {
    #[contract(int, range(min = 0))]
    pub bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub lines: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub items: ::std::option::Option<u64>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "itemKind",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub item_kind: ::std::option::Option<::std::string::String>,
}

string_enum!(ValidatedToolArtifactRecommendedToolsItem {
    Read = "read",
    Grep = "grep",
    ExplainImage = "explain_image",
});

string_enum!(ValidatedToolArtifactUnavailableReason {
    Missing = "missing",
    UnsafePath = "unsafe_path",
    Symlink = "symlink",
    NotRegular = "not_regular",
    UnsupportedFormat = "unsupported_format",
    ValidationFailed = "validation_failed",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "tools::validated_artifact")]
pub struct ValidatedToolArtifact {
    pub version: crate::lit::Int<1>,
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    pub role: ToolArtifactRole,
    pub access: ToolArtifactAccess,
    pub availability: ValidatedToolArtifactAvailability,
    pub format: ToolArtifactFormat,
    pub size: ValidatedToolArtifactSize,
    #[contract(items(max = 3))]
    #[serde(rename = "recommendedTools")]
    pub recommended_tools: ::std::vec::Vec<ValidatedToolArtifactRecommendedToolsItem>,
    #[contract(len(min = 1, max = 256))]
    pub label: ::std::string::String,
    #[serde(
        rename = "unavailableReason",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub unavailable_reason: ::std::option::Option<ValidatedToolArtifactUnavailableReason>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AskUserResultQuestionsItem {
    pub id: ::std::string::String,
    pub question: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub answer: ::std::option::Option<UserInputAnswer>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub skipped: ::std::option::Option<crate::lit::True>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct AskUserResult {
    pub questions: ::std::vec::Vec<AskUserResultQuestionsItem>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub dismissed: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "mode")]
pub enum ReadRange {
    #[serde(rename = "lines")]
    Lines {
        #[contract(int, range(gt = 0))]
        #[serde(rename = "requestedStartLine")]
        requested_start_line: u64,
        #[contract(int, range(gt = 0))]
        #[serde(rename = "requestedLimit")]
        requested_limit: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "sourceTotalLines")]
        source_total_lines: u64,
        #[contract(int, range(gt = 0))]
        #[serde(rename = "returnedStartLine")]
        returned_start_line: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "returnedEndLine")]
        returned_end_line: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "returnedContentLines")]
        returned_content_lines: u64,
        #[serde(rename = "sourceEndsWithNewline")]
        source_ends_with_newline: bool,
        #[contract(int, range(gt = 0))]
        #[serde(
            rename = "nextOffset",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        next_offset: ::std::option::Option<u64>,
        #[contract(int, range(min = 0))]
        #[serde(
            rename = "nextByteOffset",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        next_byte_offset: ::std::option::Option<u64>,
    },
    #[serde(rename = "bytes")]
    Bytes {
        #[contract(int, range(min = 0))]
        #[serde(rename = "requestedByteOffset")]
        requested_byte_offset: u64,
        #[contract(int, range(gt = 0))]
        #[serde(rename = "requestedByteLimit")]
        requested_byte_limit: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "sourceBytes")]
        source_bytes: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "returnedByteStart")]
        returned_byte_start: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "returnedByteEnd")]
        returned_byte_end: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "utf8AdjustedStart")]
        utf8_adjusted_start: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "utf8AdjustedEnd")]
        utf8_adjusted_end: u64,
        #[contract(int, range(min = 0))]
        #[serde(
            rename = "nextByteOffset",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        next_byte_offset: ::std::option::Option<u64>,
    },
}

string_enum!(SubagentPromptResultDetailsAssignmentsItemDisposition {
    Created = "created",
    FollowUp = "follow_up",
    Rejected = "rejected",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SubagentPromptResultDetailsAssignmentsItem {
    pub name: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<::std::string::String>,
    pub disposition: SubagentPromptResultDetailsAssignmentsItemDisposition,
    #[serde(
        rename = "agentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct SubagentPromptResultDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub assignments:
        ::std::option::Option<::std::vec::Vec<SubagentPromptResultDetailsAssignmentsItem>>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(SubagentStatusResultDetailsAgentsItemState {
    Running = "running",
    Waiting = "waiting",
    Idle = "idle",
    Stopped = "stopped",
    Failed = "failed",
    Interrupted = "interrupted",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct SubagentStatusResultDetailsAgentsItem {
    pub name: ::std::string::String,
    #[serde(
        rename = "agentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<::std::string::String>,
    pub state: SubagentStatusResultDetailsAgentsItemState,
    #[contract(range(min = 0, max = 100))]
    #[serde(
        rename = "contextPercent",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub context_percent: ::std::option::Option<f64>,
    #[contract(datetime)]
    #[serde(
        rename = "lastActivityAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_activity_at: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct SubagentStatusResultDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub agents: ::std::option::Option<::std::vec::Vec<SubagentStatusResultDetailsAgentsItem>>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

string_enum!(SubagentStopResultDetailsResultsItemOutcome {
    Stopped = "stopped",
    AlreadyIdle = "already_idle",
    NotFound = "not_found",
    Failed = "failed",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct SubagentStopResultDetailsResultsItem {
    pub name: ::std::string::String,
    pub outcome: SubagentStopResultDetailsResultsItemOutcome,
    #[contract(range(min = 0))]
    #[serde(
        rename = "runMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub run_ms: ::std::option::Option<f64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(passthrough)]
pub struct SubagentStopResultDetails {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub results: ::std::option::Option<::std::vec::Vec<SubagentStopResultDetailsResultsItem>>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
#[contract(union)]
pub enum ToolContentBlock {
    #[serde(rename = "text")]
    Text { text: ::std::string::String },
    #[serde(rename = "image")]
    Image {
        data: ::std::string::String,
        #[serde(rename = "mimeType")]
        mime_type: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct ToolExecutionResult {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub content: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "contentBlocks",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub content_blocks: ::std::option::Option<::std::vec::Vec<ToolContentBlock>>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub details: ::std::option::Option<::serde_json::Value>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub entries: ::std::option::Option<::std::vec::Vec<FileEntry>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub matches: ::std::option::Option<::std::vec::Vec<GrepMatch>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stdout: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stderr: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "exitCode",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub exit_code: ::std::option::Option<f64>,
}

string_enum!(ToolImageContentType {
    Image = "image",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ToolImageContent {
    #[serde(rename = "type")]
    pub type_: ToolImageContentType,
    pub data: ::std::string::String,
    #[serde(rename = "mimeType")]
    pub mime_type: ::std::string::String,
}

string_enum!(ToolTextContentType {
    Text = "text",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ToolTextContent {
    #[serde(rename = "type")]
    pub type_: ToolTextContentType,
    pub text: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct WebSearchResultDetailsResultsItem {
    pub title: ::std::string::String,
    pub url: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub content: ::std::option::Option<::std::string::String>,
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub score: ::std::option::Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct WebSearchResultDetails {
    pub query: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub answer: ::std::option::Option<::std::string::String>,
    pub results: ::std::vec::Vec<WebSearchResultDetailsResultsItem>,
}
