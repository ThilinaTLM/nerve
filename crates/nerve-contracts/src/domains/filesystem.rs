#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemFileQuery {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(int, range(gt = 0), coerce)]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub line: ::std::option::Option<u64>,
}

string_enum!(FilesystemFileResponseType {
    Text = "text",
    Image = "image",
    Video = "video",
    Audio = "audio",
    Binary = "binary",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct FilesystemFileResponse {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[serde(rename = "relativePath")]
    pub relative_path: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(range(min = 0))]
    #[serde(serialize_with = "crate::num::f64")]
    pub size: f64,
    #[contract(range(min = 0))]
    #[serde(rename = "mtimeMs", serialize_with = "crate::num::f64")]
    pub mtime_ms: f64,
    #[serde(rename = "type")]
    pub type_: FilesystemFileResponseType,
    pub binary: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub text: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "dataBase64",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub data_base64: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "mimeType",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mime_type: ::std::option::Option<::std::string::String>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "lineStart",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub line_start: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "targetLine",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub target_line: ::std::option::Option<u64>,
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub editable: ::std::option::Option<bool>,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub revision: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemFileSaveRequest {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    pub text: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    #[serde(rename = "expectedRevision")]
    pub expected_revision: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(check = "domains::undefined")]
pub struct FilesystemLocationsGetParams(pub ::serde_json::Value);
newtype!(FilesystemLocationsGetParams, ::serde_json::Value);

string_enum!(FilesystemLocationsGetResultPlatform {
    Linux = "linux",
    Darwin = "darwin",
    Win32 = "win32",
    Other = "other",
});

string_enum!(FilesystemPlaceId {
    Home = "home",
    Desktop = "desktop",
    Documents = "documents",
    Downloads = "downloads",
    Projects = "projects",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemPlace {
    pub id: FilesystemPlaceId,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
}

string_enum!(FilesystemLocationKind {
    Root = "root",
    Drive = "drive",
    Volume = "volume",
    Removable = "removable",
    Network = "network",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemLocation {
    pub kind: FilesystemLocationKind,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemLocationsGetResult {
    pub platform: FilesystemLocationsGetResultPlatform,
    #[contract(values("/", "\\"))]
    pub separator: ::std::string::String,
    #[contract(len(min = 1))]
    pub home: ::std::string::String,
    #[serde(rename = "caseInsensitive")]
    pub case_insensitive: bool,
    pub places: ::std::vec::Vec<FilesystemPlace>,
    pub locations: ::std::vec::Vec<FilesystemLocation>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct FilesystemDirectoryQuery {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "showHidden",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[contract(coerce)]
    pub show_hidden: ::std::option::Option<bool>,
}

string_enum!(FilesystemSignal {
    Git = "git",
    Package = "package",
    Workspace = "workspace",
    Python = "python",
    Rust = "rust",
    Go = "go",
});

string_enum!(FilesystemEntryKind {
    Directory = "directory",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemEntry {
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    pub kind: FilesystemEntryKind,
    pub hidden: bool,
    pub signals: ::std::vec::Vec<FilesystemSignal>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemDirectoriesListResult {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub parent: ::std::option::Option<::std::string::String>,
    pub signals: ::std::vec::Vec<FilesystemSignal>,
    pub entries: ::std::vec::Vec<FilesystemEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemDirectoriesCreateParams {
    #[contract(len(min = 1))]
    pub parent: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemDirectoriesCreateResult {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesListParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cursor: ::std::option::Option<::std::string::String>,
    #[contract(int, range(gt = 0, max = 2000), coerce)]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub limit: ::std::option::Option<u64>,
}

string_enum!(FilesystemProjectEntryKind {
    File = "file",
    Directory = "directory",
    Other = "other",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntry {
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    pub kind: FilesystemProjectEntryKind,
    pub symlink: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub ignored: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesListResult {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub path: ::std::string::String,
    pub entries: ::std::vec::Vec<FilesystemProjectEntry>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "nextCursor",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub next_cursor: ::std::option::Option<::std::string::String>,
}

string_enum!(FilesystemProjectEntriesCreateParamsKind {
    File = "file",
    Directory = "directory",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesCreateParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(
        rename = "parentPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub parent_path: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    pub kind: FilesystemProjectEntriesCreateParamsKind,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesCreateResult {
    pub entry: FilesystemProjectEntry,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesMoveParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 4096))]
    pub from: ::std::string::String,
    #[contract(len(min = 1, max = 4096))]
    pub to: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesMoveResult {
    pub entry: FilesystemProjectEntry,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesCopyParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 4096))]
    pub from: ::std::string::String,
    #[contract(len(min = 1, max = 4096))]
    pub to: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesDeleteParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(items(min = 1, max = 1000), each(len(min = 1, max = 4096)))]
    pub paths: ::std::vec::Vec<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct FilesystemProjectEntriesDeleteResult {
    pub deleted: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesTrashParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(items(min = 1, max = 1000), each(len(min = 1, max = 4096)))]
    pub paths: ::std::vec::Vec<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct FilesystemProjectEntriesTrashResult {
    pub deleted: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectMonitorSyncParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(items(max = 512), each(len(max = 4096)))]
    pub directories: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectMonitorSyncResult {
    pub active: bool,
    pub degraded: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "watchedDirectoryCount")]
    pub watched_directory_count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectMonitorClearParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectRefreshParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectRefreshResult {
    pub active: bool,
    #[contract(int, range(min = 0))]
    pub generation: u64,
}

string_enum!(FilesystemProjectPathsSearchParamsKindsItem {
    File = "file",
    Directory = "directory",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectPathsSearchParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 1024))]
    pub query: ::std::string::String,
    #[contract(int, range(gt = 0, max = 500))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub limit: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub kinds: ::std::option::Option<::std::vec::Vec<FilesystemProjectPathsSearchParamsKindsItem>>,
}

string_enum!(FilesystemProjectPathMatchKind {
    File = "file",
    Directory = "directory",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectPathMatch {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    pub kind: FilesystemProjectPathMatchKind,
    #[serde(serialize_with = "crate::num::f64")]
    pub score: f64,
    #[contract(each(int, range(min = 0)))]
    pub positions: ::std::vec::Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectPathsSearchResult {
    pub matches: ::std::vec::Vec<FilesystemProjectPathMatch>,
    pub incomplete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectContentSearchParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub query: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub regex: ::std::option::Option<bool>,
    #[serde(
        rename = "caseSensitive",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub case_sensitive: ::std::option::Option<bool>,
    #[serde(
        rename = "wholeWord",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub whole_word: ::std::option::Option<bool>,
    #[contract(items(max = 64), each(len(max = 1024)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub include: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(items(max = 64), each(len(max = 1024)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub exclude: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(
        rename = "includeIgnored",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub include_ignored: ::std::option::Option<bool>,
    #[contract(int, range(gt = 0, max = 10000))]
    #[serde(
        rename = "maxResults",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_results: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectContentMatch {
    #[contract(int, range(gt = 0))]
    pub line: u64,
    pub text: ::std::string::String,
    #[contract(each(int))]
    pub ranges: ::std::vec::Vec<(i64, i64)>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectContentFileResult {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    pub matches: ::std::vec::Vec<FilesystemProjectContentMatch>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectContentSearchResult {
    pub files: ::std::vec::Vec<FilesystemProjectContentFileResult>,
    pub truncated: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "searchedFiles")]
    pub searched_files: u64,
}

/// A file or folder whose name or path matches a search.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntryMatch {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    pub kind: FilesystemProjectPathMatchKind,
    /// UTF-16 `[start, end)` offsets into `path`.
    pub ranges: ::std::vec::Vec<(u64, u64)>,
}

/// Its request is a [`FilesystemProjectContentSearchParams`]: both searches take
/// the same options.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct FilesystemProjectEntriesSearchResult {
    pub entries: ::std::vec::Vec<FilesystemProjectEntryMatch>,
    pub truncated: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "searchedEntries")]
    pub searched_entries: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AttachmentUploadRequest {
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 256))]
    #[serde(rename = "type", default = "crate::defaults::d73")]
    pub type_: ::std::string::String,
    #[contract(len(max = 27962028))]
    #[serde(rename = "dataBase64")]
    pub data_base64: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AttachmentUploadResponse {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct FilesystemProjectUploadResponse {
    pub entries: ::std::vec::Vec<FilesystemProjectEntry>,
}

string_enum!(HtmlPreviewResourceCategory {
    Script = "script",
    Style = "style",
    Image = "image",
    Font = "font",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct HtmlPreviewApproval {
    #[contract(len(max = 2048), check = "domains::http_origin")]
    pub origin: ::std::string::String,
    pub category: HtmlPreviewResourceCategory,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct HtmlPreviewCreateRequest {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 4096))]
    pub path: ::std::string::String,
    #[contract(len(max = 1048576))]
    pub text: ::std::string::String,
    #[contract(items(max = 128))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub approvals: ::std::option::Option<::std::vec::Vec<HtmlPreviewApproval>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct HtmlPreviewCreateResponse {
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub id: ::std::string::String,
    #[contract(regex = r#"^\/html-preview\/[a-f0-9]{64}\/document$"#)]
    pub url: ::std::string::String,
}

string_enum!(HtmlPreviewResourceMessageType {
    NerveHtmlPreviewResource = "nerve:html-preview-resource",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct HtmlPreviewResourceMessage {
    #[serde(rename = "type")]
    pub type_: HtmlPreviewResourceMessageType,
    pub category: HtmlPreviewResourceCategory,
    #[contract(len(max = 4096), url)]
    pub url: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct HtmlPreviewRevokeRequest {
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub id: ::std::string::String,
}

pub type FilesystemDirectoriesListParams = FilesystemDirectoryQuery;

pub type FilesystemProjectEntriesListResultEntriesItem = FilesystemProjectEntry;

pub type FilesystemProjectEntriesListResultEntriesItemKind = FilesystemProjectEntryKind;

pub type FilesystemProjectEntriesCreateResultEntry = FilesystemProjectEntry;

pub type FilesystemProjectEntriesCreateResultEntryKind = FilesystemProjectEntryKind;

pub type FilesystemProjectEntriesMoveResultEntry = FilesystemProjectEntry;

pub type FilesystemProjectEntriesMoveResultEntryKind = FilesystemProjectEntryKind;

pub type FilesystemProjectEntriesCopyResult = FilesystemProjectEntriesMoveResult;

pub type FilesystemProjectMonitorClearResult = FilesystemProjectMonitorSyncResult;
