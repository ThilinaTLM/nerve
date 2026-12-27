#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(PackKind {
    Runtime = "runtime",
    SpeechModel = "speech-model",
    TranscriptionModel = "transcription-model",
});

string_enum!(PackInstallStatus {
    Unsupported = "unsupported",
    NotInstalled = "not_installed",
    Downloading = "downloading",
    Installed = "installed",
    Failed = "failed",
});

string_enum!(SpeechVoiceGender {
    Female = "female",
    Male = "male",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SpeechVoice {
    #[contract(len(min = 1, max = 64))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[contract(len(min = 2, max = 16))]
    pub language: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub gender: ::std::option::Option<SpeechVoiceGender>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PackState {
    #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
    pub id: ::std::string::String,
    pub kind: PackKind,
    pub title: ::std::string::String,
    pub description: ::std::string::String,
    pub license: ::std::string::String,
    pub source: ::std::string::String,
    pub version: ::std::string::String,
    #[contract(each(regex = "^[a-z0-9][a-z0-9.-]*$", len(min = 1, max = 64)))]
    pub requires: ::std::vec::Vec<::std::string::String>,
    pub status: PackInstallStatus,
    #[contract(int, range(min = 0))]
    #[serde(rename = "downloadBytes")]
    pub download_bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "totalDownloadBytes")]
    pub total_download_bytes: u64,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "receivedBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub received_bytes: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "diskBytes",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub disk_bytes: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub voices: ::std::option::Option<::std::vec::Vec<SpeechVoice>>,
    #[serde(
        rename = "defaultVoice",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_voice: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub languages: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct PacksListParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(PacksListParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PacksListResult {
    pub packs: ::std::vec::Vec<PackState>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PacksInstallParams {
    #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
    pub id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PacksInstallResult {
    pub pack: PackState,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PacksCancelParams {
    #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
    pub id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PacksCancelResult {
    pub pack: PackState,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PacksRemoveParams {
    #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
    pub id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PacksRemoveResult {
    pub pack: PackState,
}

string_enum!(InstalledPackManifestPlatform {
    Any = "any",
    LinuxX64 = "linux-x64",
    LinuxArm64 = "linux-arm64",
    DarwinX64 = "darwin-x64",
    DarwinArm64 = "darwin-arm64",
    Win32X64 = "win32-x64",
    Win32Arm64 = "win32-arm64",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledPackManifestFilesItem {
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    pub path: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub sha256: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledPackManifest {
    #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub version: ::std::string::String,
    #[contract(
        literal_first = "any",
        values(
            "linux-x64",
            "linux-arm64",
            "darwin-x64",
            "darwin-arm64",
            "win32-x64",
            "win32-arm64"
        )
    )]
    pub platform: InstalledPackManifestPlatform,
    #[contract(datetime)]
    #[serde(rename = "installedAt")]
    pub installed_at: ::std::string::String,
    pub files: ::std::vec::Vec<InstalledPackManifestFilesItem>,
}

string_enum!(PackVariantPlatform {
    Any = "any",
    LinuxX64 = "linux-x64",
    LinuxArm64 = "linux-arm64",
    DarwinX64 = "darwin-x64",
    DarwinArm64 = "darwin-arm64",
    Win32X64 = "win32-x64",
    Win32Arm64 = "win32-arm64",
});

string_enum!(PackFileExtractFormat {
    Tgz = "tgz",
    Zip = "zip",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PackFileExtract {
    pub format: PackFileExtractFormat,
    #[contract(len(min = 1, max = 512))]
    pub entry: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PackFile {
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    pub path: ::std::string::String,
    #[contract(url)]
    pub url: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub sha256: ::std::string::String,
    #[contract(int, range(gt = 0))]
    pub size: u64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub extract: ::std::option::Option<PackFileExtract>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "domains::pack_variant")]
pub struct PackVariant {
    #[contract(
        literal_first = "any",
        values(
            "linux-x64",
            "linux-arm64",
            "darwin-x64",
            "darwin-arm64",
            "win32-x64",
            "win32-arm64"
        )
    )]
    pub platform: PackVariantPlatform,
    #[contract(items(min = 1))]
    pub files: ::std::vec::Vec<PackFile>,
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub library: ::std::option::Option<::std::string::String>,
}

string_enum!(PackDefinitionSpeechEngine {
    Kokoro = "kokoro",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PackDefinitionSpeech {
    pub engine: PackDefinitionSpeechEngine,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "sampleRate")]
    pub sample_rate: u64,
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    pub model: ::std::string::String,
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    #[serde(rename = "voicesDir")]
    pub voices_dir: ::std::string::String,
    #[contract(items(min = 1))]
    pub voices: ::std::vec::Vec<SpeechVoice>,
    #[contract(len(min = 1))]
    #[serde(rename = "defaultVoice")]
    pub default_voice: ::std::string::String,
}

string_enum!(PackDefinitionTranscriptionEngine {
    ParakeetTdt = "parakeet-tdt",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct TranscriptionFiles {
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    pub encoder: ::std::string::String,
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    #[serde(rename = "decoderJoint")]
    pub decoder_joint: ::std::string::String,
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    pub preprocessor: ::std::string::String,
    #[contract(
        len(min = 1, max = 256),
        regex = r#"^(?!\/)(?!.*(?:^|\/)\.\.(?:\/|$))[A-Za-z0-9._/-]+$"#
    )]
    pub vocab: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PackDefinitionTranscription {
    pub engine: PackDefinitionTranscriptionEngine,
    pub files: TranscriptionFiles,
    #[contract(items(min = 1), each(len(min = 2, max = 8)))]
    pub languages: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PackDefinition {
    #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
    pub id: ::std::string::String,
    pub kind: PackKind,
    #[contract(len(min = 1, max = 64))]
    pub version: ::std::string::String,
    #[contract(len(min = 1))]
    pub title: ::std::string::String,
    #[contract(len(min = 1))]
    pub description: ::std::string::String,
    #[contract(len(min = 1))]
    pub license: ::std::string::String,
    #[contract(len(min = 1))]
    pub source: ::std::string::String,
    #[contract(each(regex = "^[a-z0-9][a-z0-9.-]*$", len(min = 1, max = 64)))]
    pub requires: ::std::vec::Vec<::std::string::String>,
    #[contract(items(min = 1))]
    pub variants: ::std::vec::Vec<PackVariant>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub speech: ::std::option::Option<PackDefinitionSpeech>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub transcription: ::std::option::Option<PackDefinitionTranscription>,
}

string_enum!(PackPlatform {
    LinuxX64 = "linux-x64",
    LinuxArm64 = "linux-arm64",
    DarwinX64 = "darwin-x64",
    DarwinArm64 = "darwin-arm64",
    Win32X64 = "win32-x64",
    Win32Arm64 = "win32-arm64",
});
