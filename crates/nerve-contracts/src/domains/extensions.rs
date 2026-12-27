#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(ExtensionViewSectionType {
    Text = "text",
    Markdown = "markdown",
    Links = "links",
    Table = "table",
    Artifacts = "artifacts",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionToolResultDetailsSectionsItem {
    #[contract(regex = "^[a-z][a-z0-9_-]{0,31}$")]
    pub id: ::std::string::String,
    #[serde(rename = "type")]
    pub type_: ExtensionViewSectionType,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[serde(serialize_with = "crate::num::js")]
    pub value: ::serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct ExtensionToolResultDetails {
    pub extension: ::std::string::String,
    pub tool: ::std::string::String,
    pub sections: ::std::vec::Vec<ExtensionToolResultDetailsSectionsItem>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionEntry {
    #[contract(int, range(gt = 0))]
    pub version: u64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub settings:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ProfileExtensions {
    #[contract(keys(regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub recommendations: ::std::option::Option<crate::Record<ExtensionEntry>>,
    #[contract(keys(regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub requirements: ::std::option::Option<crate::Record<ExtensionEntry>>,
}

string_enum!(ExtensionToolViewHeaderFormat {
    Text = "text",
    Path = "path",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionToolViewHeader {
    #[contract(len(min = 1))]
    pub argument: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub format: ::std::option::Option<ExtensionToolViewHeaderFormat>,
}

string_enum!(ExtensionViewSectionLive {
    Stream = "stream",
    Transient = "transient",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewSection {
    #[contract(regex = "^[a-z][a-z0-9_-]{0,31}$")]
    pub id: ::std::string::String,
    #[serde(rename = "type")]
    pub type_: ExtensionViewSectionType,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub live: ::std::option::Option<ExtensionViewSectionLive>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionToolView {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub header: ::std::option::Option<ExtensionToolViewHeader>,
    #[contract(items(max = 3), each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub meta: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(items(min = 1))]
    pub sections: ::std::vec::Vec<ExtensionViewSection>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "scope")]
pub enum ExtensionTarget {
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
    #[contract(strict)]
    #[serde(rename = "conversation")]
    Conversation {
        #[contract(len(min = 1))]
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsGetParams {
    pub target: ExtensionTarget,
}

string_enum!(ExtensionLucideIcon {
    Blocks = "blocks",
    Eye = "eye",
    Globe = "globe",
    ImagePlus = "image-plus",
    Layers = "layers",
    Workflow = "workflow",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum ExtensionIcon {
    #[contract(strict)]
    #[serde(rename = "lucide")]
    Lucide { name: ExtensionLucideIcon },
    #[contract(strict)]
    #[serde(rename = "svg")]
    Svg {
        #[contract(starts_with = "data:image/svg+xml,")]
        src: ::std::string::String,
    },
}

string_enum!(ExtensionPermissionsModelsItem {
    Image = "image",
    Vision = "vision",
    Text = "text",
});

string_enum!(ExtensionPermissionsFrameItem {
    ChatStartConversation = "chat.startConversation",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionPermissions {
    #[contract(each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub network: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub models: ::std::option::Option<::std::vec::Vec<ExtensionPermissionsModelsItem>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub frame: ::std::option::Option<::std::vec::Vec<ExtensionPermissionsFrameItem>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ExtensionMetadataContributesNamespacesItemEnabledBy {
    Variant0(::std::string::String),
    Variant1(::std::vec::Vec<::std::string::String>),
}
impl ::std::convert::From<::std::string::String>
    for ExtensionMetadataContributesNamespacesItemEnabledBy
{
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<::std::string::String>>
    for ExtensionMetadataContributesNamespacesItemEnabledBy
{
    fn from(value: ::std::vec::Vec<::std::string::String>) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionMetadataContributesNamespacesItem {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "enabledBy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub enabled_by: ::std::option::Option<ExtensionMetadataContributesNamespacesItemEnabledBy>,
    #[serde(
        rename = "requiresAccount",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub requires_account: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub helper: ::std::option::Option<bool>,
    pub summary: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionMetadataContributesToolsItem {
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    pub description: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionMetadataContributes {
    pub namespaces: ::std::vec::Vec<ExtensionMetadataContributesNamespacesItem>,
    pub tools: ::std::vec::Vec<ExtensionMetadataContributesToolsItem>,
    pub skills: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionMetadata {
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    pub description: ::std::string::String,
    pub icon: ExtensionIcon,
    pub source: Source,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "settingsVersion")]
    pub settings_version: u64,
    #[serde(rename = "enabledByDefault")]
    pub enabled_by_default: bool,
    pub permissions: ExtensionPermissions,
    pub contributes: ExtensionMetadataContributes,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingsSchemaSectionsItem {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub title: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldBooleanVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String> for SettingFieldBooleanVisibleWhenEquals {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldBooleanVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldBooleanVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldBooleanVisibleWhenEquals,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldStringVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String> for SettingFieldStringVisibleWhenEquals {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldStringVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldStringVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldStringVisibleWhenEquals,
}

string_enum!(SettingFieldStringFormat {
    Url = "url",
    Text = "text",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldNumberVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String> for SettingFieldNumberVisibleWhenEquals {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldNumberVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldNumberVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldNumberVisibleWhenEquals,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldEnumVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String> for SettingFieldEnumVisibleWhenEquals {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldEnumVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldEnumVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldEnumVisibleWhenEquals,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldEnumOptionsItem {
    pub value: ::std::string::String,
    pub label: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldAccountVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String> for SettingFieldAccountVisibleWhenEquals {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldAccountVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldAccountVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldAccountVisibleWhenEquals,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldAccountKind {
    Variant0(#[contract(len(min = 1))] ::std::string::String),
    Variant1(
        #[contract(items(min = 1), each(len(min = 1)))] ::std::vec::Vec<::std::string::String>,
    ),
}
impl ::std::convert::From<::std::string::String> for SettingFieldAccountKind {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<::std::string::String>> for SettingFieldAccountKind {
    fn from(value: ::std::vec::Vec<::std::string::String>) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldModelVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String> for SettingFieldModelVisibleWhenEquals {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldModelVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldModelVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldModelVisibleWhenEquals,
}

string_enum!(SettingFieldModelCapability {
    Vision = "vision",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldImageModelVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String> for SettingFieldImageModelVisibleWhenEquals {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldImageModelVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldImageModelVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldImageModelVisibleWhenEquals,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldAgentProfileVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String> for SettingFieldAgentProfileVisibleWhenEquals {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldAgentProfileVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldAgentProfileVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldAgentProfileVisibleWhenEquals,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum SettingFieldPermissionRuleSetVisibleWhenEquals {
    Variant0(::std::string::String),
    Variant1(bool),
}
impl ::std::convert::From<::std::string::String>
    for SettingFieldPermissionRuleSetVisibleWhenEquals
{
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<bool> for SettingFieldPermissionRuleSetVisibleWhenEquals {
    fn from(value: bool) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingFieldPermissionRuleSetVisibleWhen {
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    pub field: ::std::string::String,
    pub equals: SettingFieldPermissionRuleSetVisibleWhenEquals,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum SettingField {
    #[contract(strict, tag_at = 6)]
    #[serde(rename = "boolean")]
    Boolean {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldBooleanVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
        default: bool,
    },
    #[contract(strict, tag_at = 6)]
    #[serde(rename = "string")]
    String {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldStringVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        default: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        format: ::std::option::Option<SettingFieldStringFormat>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        placeholder: ::std::option::Option<::std::string::String>,
        #[contract(int, range(gt = 0))]
        #[serde(
            rename = "maxLength",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        max_length: ::std::option::Option<u64>,
    },
    #[contract(strict, tag_at = 6)]
    #[serde(rename = "number")]
    Number {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldNumberVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
        #[serde(
            default,
            skip_serializing_if = "::std::option::Option::is_none",
            serialize_with = "crate::num::opt"
        )]
        default: ::std::option::Option<f64>,
        #[serde(
            default,
            skip_serializing_if = "::std::option::Option::is_none",
            serialize_with = "crate::num::opt"
        )]
        min: ::std::option::Option<f64>,
        #[serde(
            default,
            skip_serializing_if = "::std::option::Option::is_none",
            serialize_with = "crate::num::opt"
        )]
        max: ::std::option::Option<f64>,
        #[contract(range(gt = 0))]
        #[serde(
            default,
            skip_serializing_if = "::std::option::Option::is_none",
            serialize_with = "crate::num::opt"
        )]
        step: ::std::option::Option<f64>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        unit: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict, tag_at = 6)]
    #[serde(rename = "enum")]
    Enum {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldEnumVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
        default: ::std::string::String,
        #[contract(items(min = 1))]
        options: ::std::vec::Vec<SettingFieldEnumOptionsItem>,
    },
    #[contract(strict, tag_at = 6, check = "extensions::account_field")]
    #[serde(rename = "account")]
    Account {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldAccountVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        kind: ::std::option::Option<SettingFieldAccountKind>,
        #[contract(
            regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
            message = "must be kebab-case"
        )]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        platform: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict, tag_at = 6)]
    #[serde(rename = "model")]
    Model {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldModelVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        capability: ::std::option::Option<SettingFieldModelCapability>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        reasoning: ::std::option::Option<bool>,
    },
    #[contract(strict, tag_at = 6)]
    #[serde(rename = "imageModel")]
    ImageModel {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldImageModelVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
    },
    #[contract(strict, tag_at = 6)]
    #[serde(rename = "agentProfile")]
    AgentProfile {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldAgentProfileVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
    },
    #[contract(strict, tag_at = 6)]
    #[serde(rename = "permissionRuleSet")]
    PermissionRuleSet {
        #[contract(len(min = 1))]
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        section: ::std::option::Option<::std::string::String>,
        #[contract(items(min = 1))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        scopes: ::std::option::Option<::std::vec::Vec<ConversationScope>>,
        #[serde(
            rename = "visibleWhen",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        visible_when: ::std::option::Option<SettingFieldPermissionRuleSetVisibleWhen>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        advanced: ::std::option::Option<bool>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct SettingsSchema {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub sections: ::std::option::Option<::std::vec::Vec<SettingsSchemaSectionsItem>>,
    #[contract(keys(regex = "^[a-z][A-Za-z0-9]*$", len(max = 64)))]
    pub fields: crate::Record<SettingField>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AccountSecretField {
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub help: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub multiline: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "scheme")]
pub enum AccountAuth {
    #[contract(strict)]
    #[serde(rename = "basic")]
    Basic {
        #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
        user: ::std::string::String,
        #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        secret: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict)]
    #[serde(rename = "bearer")]
    Bearer {
        #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        secret: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict)]
    #[serde(rename = "header")]
    Header {
        #[contract(regex = "^[A-Za-z0-9-]+$")]
        name: ::std::string::String,
        #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        secret: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict)]
    #[serde(rename = "query")]
    Query {
        #[contract(len(min = 1, max = 128))]
        name: ::std::string::String,
        #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        secret: ::std::option::Option<::std::string::String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AccountKindAuth {
    Variant0(AccountAuth),
    Variant1(#[contract(items(min = 1))] ::std::vec::Vec<AccountAuth>),
}
impl ::std::convert::From<AccountAuth> for AccountKindAuth {
    fn from(value: AccountAuth) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<AccountAuth>> for AccountKindAuth {
    fn from(value: ::std::vec::Vec<AccountAuth>) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(AccountOAuth2ProviderType {
    Oauth2 = "oauth2",
});

string_enum!(AccountOAuth2ProviderFlowsItem {
    AuthorizationCode = "authorization_code",
    DeviceCode = "device_code",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AccountOAuth2ProviderUserinfo {
    #[contract(len(min = 1, max = 2048))]
    pub url: ::std::string::String,
    #[contract(keys(regex = "^[a-z][A-Za-z0-9]*$", len(max = 64)), each(len(min = 1)))]
    pub identity: crate::Record<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AccountOAuth2Provider {
    #[serde(rename = "type")]
    pub type_: AccountOAuth2ProviderType,
    #[contract(items(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub flows: ::std::option::Option<::std::vec::Vec<AccountOAuth2ProviderFlowsItem>>,
    #[contract(len(min = 1, max = 2048))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub discovery: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 2048))]
    #[serde(
        rename = "authorizationUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub authorization_url: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 2048))]
    #[serde(
        rename = "tokenUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub token_url: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 2048))]
    #[serde(
        rename = "deviceAuthorizationUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub device_authorization_url: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 2048))]
    #[serde(
        rename = "revocationUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub revocation_url: ::std::option::Option<::std::string::String>,
    #[contract(each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub scopes: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    #[serde(
        rename = "clientIdField",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub client_id_field: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 64), regex = "^[a-z][A-Za-z0-9]*$")]
    #[serde(
        rename = "clientSecret",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub client_secret: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "authorizationParams",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub authorization_params: ::std::option::Option<crate::Record<::std::string::String>>,
    #[contract(
        len(max = 200),
        regex = r#"^\/(?:[A-Za-z0-9._~-]+\/)*[A-Za-z0-9._~-]*$"#,
        check = "domains::redirect_segments"
    )]
    #[serde(
        rename = "redirectPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub redirect_path: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub userinfo: ::std::option::Option<AccountOAuth2ProviderUserinfo>,
}

string_enum!(AccountKindProviderVariant1 {
    Extension = "extension",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AccountKindProvider {
    Variant0(AccountOAuth2Provider),
    Variant1(AccountKindProviderVariant1),
}
impl ::std::convert::From<AccountOAuth2Provider> for AccountKindProvider {
    fn from(value: AccountOAuth2Provider) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<AccountKindProviderVariant1> for AccountKindProvider {
    fn from(value: AccountKindProviderVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "extensions::account_secrets")]
pub struct AccountKind {
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[contract(regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub platform: ::std::option::Option<::std::string::String>,
    #[contract(keys(regex = "^[a-z][A-Za-z0-9]*$", len(max = 64)))]
    #[contract(check = "extensions::account_fields")]
    pub fields: crate::Record<SettingField>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub secret: ::std::option::Option<AccountSecretField>,
    #[contract(keys(regex = "^[a-z][A-Za-z0-9]*$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub secrets: ::std::option::Option<crate::Record<AccountSecretField>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auth: ::std::option::Option<AccountKindAuth>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub provider: ::std::option::Option<AccountKindProvider>,
    #[contract(each(len(min = 1)))]
    #[serde(
        rename = "signInOrigins",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub sign_in_origins: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origins: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub test: ::std::option::Option<crate::lit::True>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PlatformUse {
    #[contract(regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    pub platform: ::std::string::String,
    #[contract(each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub scopes: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origins: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

string_enum!(ExtensionViewEnabledSourceLayer {
    Default = "default",
    User = "user",
    Project = "project",
    Profile = "profile",
    Conversation = "conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewEnabledSource {
    pub layer: ExtensionViewEnabledSourceLayer,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub locked: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewEnabled {
    pub value: bool,
    pub source: ExtensionViewEnabledSource,
}

string_enum!(ExtensionViewFieldsValueSourceLayer {
    Default = "default",
    User = "user",
    Project = "project",
    Profile = "profile",
    Conversation = "conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewFieldsValueSource {
    pub layer: ExtensionViewFieldsValueSourceLayer,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub profile: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub locked: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewFieldsValue {
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub value: ::std::option::Option<::serde_json::Value>,
    pub source: ExtensionViewFieldsValueSource,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ExtensionViewStored {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(serialize_with = "crate::num::js")]
    pub settings: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewAvailabilityValueVariant0 {
    pub configured: bool,
    pub available: crate::lit::True,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewAvailabilityValueVariant1 {
    pub configured: bool,
    pub available: crate::lit::False,
    pub reason: ::std::string::String,
    pub fix: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ExtensionViewAvailabilityValue {
    Variant0(ExtensionViewAvailabilityValueVariant0),
    Variant1(ExtensionViewAvailabilityValueVariant1),
}
impl ::std::convert::From<ExtensionViewAvailabilityValueVariant0>
    for ExtensionViewAvailabilityValue
{
    fn from(value: ExtensionViewAvailabilityValueVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ExtensionViewAvailabilityValueVariant1>
    for ExtensionViewAvailabilityValue
{
    fn from(value: ExtensionViewAvailabilityValueVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewToolAvailabilityValueVariant0 {
    pub configured: bool,
    pub available: crate::lit::True,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionViewToolAvailabilityValueVariant1 {
    pub configured: bool,
    pub available: crate::lit::False,
    pub reason: ::std::string::String,
    pub fix: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ExtensionViewToolAvailabilityValue {
    Variant0(ExtensionViewToolAvailabilityValueVariant0),
    Variant1(ExtensionViewToolAvailabilityValueVariant1),
}
impl ::std::convert::From<ExtensionViewToolAvailabilityValueVariant0>
    for ExtensionViewToolAvailabilityValue
{
    fn from(value: ExtensionViewToolAvailabilityValueVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ExtensionViewToolAvailabilityValueVariant1>
    for ExtensionViewToolAvailabilityValue
{
    fn from(value: ExtensionViewToolAvailabilityValueVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionView {
    pub metadata: ExtensionMetadata,
    #[serde(rename = "settingsSchema")]
    pub settings_schema: SettingsSchema,
    #[serde(rename = "accountKinds")]
    pub account_kinds: ::std::vec::Vec<AccountKind>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub uses: ::std::option::Option<::std::vec::Vec<PlatformUse>>,
    pub enabled: ExtensionViewEnabled,
    pub fields: crate::Record<ExtensionViewFieldsValue>,
    pub stored: ::std::option::Option<ExtensionViewStored>,
    #[serde(rename = "readOnly")]
    pub read_only: bool,
    pub locked: ::std::vec::Vec<::std::string::String>,
    pub availability: crate::Record<ExtensionViewAvailabilityValue>,
    #[serde(
        rename = "toolAvailability",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_availability: ::std::option::Option<crate::Record<ExtensionViewToolAvailabilityValue>>,
}

string_enum!(ExtensionsGetResultFileStatus {
    Ready = "ready",
    Missing = "missing",
    Unavailable = "unavailable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsGetResultFile {
    pub status: ExtensionsGetResultFileStatus,
    pub path: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    pub digest: ::std::string::String,
    #[serde(rename = "trustState")]
    pub trust_state: ::std::option::Option<TrustState>,
}

string_enum!(ExtensionsGetResultDiagnosticsItemLevel {
    Error = "error",
    Warning = "warning",
});

string_enum!(ExtensionsGetResultDiagnosticsItemCode {
    UnknownExtension = "unknown-extension",
    NewerVersion = "newer-version",
    UpgradeFailed = "upgrade-failed",
    InvalidValue = "invalid-value",
    UnknownField = "unknown-field",
    ScopeNotAllowed = "scope-not-allowed",
    FileUnavailable = "file-unavailable",
    ProjectNeedsReview = "project-needs-review",
    ProjectDeclined = "project-declined",
});

string_enum!(ExtensionsGetResultDiagnosticsItemLayer {
    User = "user",
    Project = "project",
    Profile = "profile",
    Conversation = "conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsGetResultDiagnosticsItem {
    pub level: ExtensionsGetResultDiagnosticsItemLevel,
    pub code: ExtensionsGetResultDiagnosticsItemCode,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pointer: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "extensionId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub extension_id: ::std::option::Option<::std::string::String>,
    pub layer: ExtensionsGetResultDiagnosticsItemLayer,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub field: ::std::option::Option<::std::string::String>,
}

string_enum!(ExtensionState {
    Enabled = "enabled",
    PendingConsent = "pending_consent",
    Incompatible = "incompatible",
    Invalid = "invalid",
    Shadowed = "shadowed",
});

string_enum!(ExtensionConsentItemKind {
    Network = "network",
    Account = "account",
    Model = "model",
    Frame = "frame",
    Tools = "tools",
    Namespace = "namespace",
    Ui = "ui",
    Code = "code",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionConsentItem {
    pub kind: ExtensionConsentItemKind,
    pub text: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub broad: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionConsent {
    pub update: bool,
    #[contract(len(min = 1))]
    #[serde(rename = "contentHash")]
    pub content_hash: ::std::string::String,
    pub items: ::std::vec::Vec<ExtensionConsentItem>,
    pub text: ::std::string::String,
}

string_enum!(ExtensionCatalogEntryTrustState {
    NeedsReview = "needs_review",
    Declined = "declined",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionCatalogEntry {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    pub source: Source,
    pub state: ExtensionState,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub version: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "sdkVersion",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub sdk_version: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "shadowedBy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shadowed_by: ::std::option::Option<Source>,
    pub diagnostics: ::std::vec::Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub adds: ::std::option::Option<::std::vec::Vec<ExtensionConsentItem>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub consent: ::std::option::Option<ExtensionConsent>,
    #[serde(
        rename = "trustState",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trust_state: ::std::option::Option<ExtensionCatalogEntryTrustState>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsGetResultImageModelsItem {
    pub provider: ::std::string::String,
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
    pub label: ::std::string::String,
    pub ready: bool,
}

string_enum!(ExtensionsGetResultUnknownItemLayer {
    User = "user",
    Project = "project",
    Profile = "profile",
    Conversation = "conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsGetResultUnknownItem {
    pub id: ::std::string::String,
    pub layer: ExtensionsGetResultUnknownItemLayer,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsGetResult {
    pub target: ExtensionTarget,
    pub extensions: ::std::vec::Vec<ExtensionView>,
    pub file: ExtensionsGetResultFile,
    pub diagnostics: ::std::vec::Vec<ExtensionsGetResultDiagnosticsItem>,
    pub catalog: ::std::vec::Vec<ExtensionCatalogEntry>,
    #[serde(rename = "imageModels")]
    pub image_models: ::std::vec::Vec<ExtensionsGetResultImageModelsItem>,
    pub unknown: ::std::vec::Vec<ExtensionsGetResultUnknownItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsSaveParamsExpected {
    #[contract(int, range(min = 0))]
    pub revision: u64,
    #[contract(len(min = 1))]
    pub digest: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ExtensionsSaveParamsEntry {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub settings:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsSaveParams {
    pub target: ExtensionTarget,
    pub expected: ExtensionsSaveParamsExpected,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    pub id: ::std::string::String,
    pub entry: ExtensionsSaveParamsEntry,
}

string_enum!(ExtensionsSaveResultInvalidIssuesItemCode {
    UnknownField = "unknown-field",
    InvalidValue = "invalid-value",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsSaveResultInvalidIssuesItem {
    pub code: ExtensionsSaveResultInvalidIssuesItemCode,
    pub field: ::std::string::String,
    pub message: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum ExtensionsSaveResult {
    #[contract(strict)]
    #[serde(rename = "saved")]
    Saved { view: ExtensionsGetResult },
    #[contract(strict)]
    #[serde(rename = "conflict")]
    Conflict,
    #[contract(strict)]
    #[serde(rename = "unavailable")]
    Unavailable,
    #[contract(strict)]
    #[serde(rename = "read-only")]
    ReadOnly { message: ::std::string::String },
    #[contract(strict)]
    #[serde(rename = "invalid")]
    Invalid {
        issues: ::std::vec::Vec<ExtensionsSaveResultInvalidIssuesItem>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsResetParamsExpected {
    #[contract(int, range(min = 0))]
    pub revision: u64,
    #[contract(len(min = 1))]
    pub digest: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsResetParams {
    pub target: ExtensionTarget,
    pub expected: ExtensionsResetParamsExpected,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    pub id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub fields: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsTrustProjectParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "expectedDigest")]
    pub expected_digest: ::std::string::String,
    pub trusted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum ExtensionsTrustProjectResult {
    #[contract(strict)]
    #[serde(rename = "saved")]
    Saved {
        #[serde(rename = "trustState")]
        trust_state: TrustState,
        view: ExtensionsGetResult,
    },
    #[contract(strict)]
    #[serde(rename = "conflict")]
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "scope")]
pub enum ExtensionsReloadParamsTarget {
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
pub struct ExtensionsReloadParams {
    pub target: ExtensionsReloadParamsTarget,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "status")]
pub enum ExtensionsReloadResult {
    #[contract(strict)]
    #[serde(rename = "saved")]
    Saved { view: ExtensionsGetResult },
    #[contract(strict)]
    #[serde(rename = "changed")]
    Changed { view: ExtensionsGetResult },
    #[contract(strict)]
    #[serde(rename = "not_found")]
    NotFound,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiContributionsParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionUiPreviewMatch {
    #[contract(each(
        regex = r#"^\.[a-z0-9][a-z0-9_-]*(?:\.[a-z0-9][a-z0-9_-]*)*$"#,
        message = "must look like .csv",
        len(max = 32)
    ))]
    pub extensions: ::std::vec::Vec<::std::string::String>,
}

string_enum!(PreviewEditMode {
    Source = "source",
    Custom = "custom",
    None = "none",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionUiPreview {
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    #[serde(rename = "extensionName")]
    pub extension_name: ::std::string::String,
    pub source: Layer,
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    pub label: ::std::string::String,
    #[contract(len(min = 1, max = 2048))]
    #[serde(rename = "frameUrl")]
    pub frame_url: ::std::string::String,
    #[serde(rename = "match")]
    pub match_: ExtensionUiPreviewMatch,
    pub edit: PreviewEditMode,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionUiPage {
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    #[serde(rename = "extensionName")]
    pub extension_name: ::std::string::String,
    pub source: Layer,
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    pub label: ::std::string::String,
    #[contract(len(min = 1, max = 2048))]
    #[serde(rename = "frameUrl")]
    pub frame_url: ::std::string::String,
    pub icon: ::std::string::String,
    #[serde(rename = "newMenu")]
    pub new_menu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionUiFrameItem {
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    #[serde(rename = "extensionName")]
    pub extension_name: ::std::string::String,
    pub source: Layer,
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    pub label: ::std::string::String,
    #[contract(len(min = 1, max = 2048))]
    #[serde(rename = "frameUrl")]
    pub frame_url: ::std::string::String,
    pub icon: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiContributionsResult {
    #[contract(len(min = 1, max = 2048))]
    #[serde(rename = "baseCssUrl")]
    pub base_css_url: ::std::string::String,
    pub previews: ::std::vec::Vec<ExtensionUiPreview>,
    pub pages: ::std::vec::Vec<ExtensionUiPage>,
    pub panels: ::std::vec::Vec<ExtensionUiFrameItem>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsUiThemesParams {}

string_enum!(BridgeThemeKind {
    Light = "light",
    Dark = "dark",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionUiThemeTokens {
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub background: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub foreground: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub primary: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub success: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub warning: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub info: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub destructive: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "destructive-solid")]
    pub destructive_solid: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-variable")]
    pub syntax_variable: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-punctuation")]
    pub syntax_punctuation: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-comment")]
    pub syntax_comment: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-keyword")]
    pub syntax_keyword: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-string")]
    pub syntax_string: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-number")]
    pub syntax_number: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-function")]
    pub syntax_function: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-type")]
    pub syntax_type: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-property")]
    pub syntax_property: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionUiTheme {
    pub id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    #[serde(rename = "extensionName")]
    pub extension_name: ::std::string::String,
    pub label: ::std::string::String,
    pub kind: BridgeThemeKind,
    pub tokens: ExtensionUiThemeTokens,
    #[serde(rename = "tokensCss")]
    pub tokens_css: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionUiThemes {
    pub themes: ::std::vec::Vec<ExtensionUiTheme>,
}

string_enum!(BridgeContributionKind {
    Preview = "preview",
    Page = "page",
    Panel = "panel",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionUiContributionRef {
    pub kind: BridgeContributionKind,
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsUiFileInfoParamsParams {}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiFileInfoParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiFileInfoParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiFileInfoResult {
    pub path: ::std::string::String,
    pub name: ::std::string::String,
    pub extension: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub size: u64,
    #[serde(
        rename = "modifiedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub modified_at: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsUiFileReadParamsParams {
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub offset: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0, max = 1048576))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub length: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiFileReadParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiFileReadParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiFileReadResult {
    #[contract(int, range(min = 0))]
    pub offset: u64,
    #[serde(rename = "dataBase64")]
    pub data_base64: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub length: u64,
    #[contract(int, range(min = 0))]
    pub size: u64,
    pub eof: bool,
}

string_enum!(ExtensionsUiFileWriteParamsParamsEncoding {
    Utf8 = "utf8",
    Base64 = "base64",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiFileWriteParamsParams {
    pub content: ::std::string::String,
    pub encoding: ExtensionsUiFileWriteParamsParamsEncoding,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiFileWriteParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiFileWriteParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiFileWriteResult {
    #[contract(int, range(min = 0))]
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiSettingsGetParamsParams {
    #[contract(len(min = 1, max = 128))]
    pub key: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiSettingsGetParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiSettingsGetParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ExtensionsUiSettingsGetResult {
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub value: ::std::option::Option<::serde_json::Value>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsUiProjectInfoParamsParams {}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiProjectInfoParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiProjectInfoParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiProjectInfoResult {
    pub id: ::std::string::String,
    pub name: ::std::string::String,
    pub directory: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiBackendCallParamsParams {
    #[contract(len(min = 1, max = 128))]
    pub method: ::std::string::String,
    #[contract(check = "extensions::call_args_size")]
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub args: ::std::option::Option<::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiBackendCallParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiBackendCallParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ExtensionsUiBackendCallResult {
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub value: ::std::option::Option<::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiChatStartConversationParamsParams {
    #[contract(len(min = 1, max = 100000))]
    pub prompt: ::std::string::String,
    #[contract(len(min = 1, max = 200))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 128))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 128))]
    #[serde(
        rename = "agentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub agent_profile: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 128))]
    #[serde(
        rename = "permissionRuleSet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_set: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub send: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub open: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiChatStartConversationParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiChatStartConversationParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiChatStartConversationResult {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreGetParamsParams {
    #[contract(len(min = 1, max = 128), regex = "^[A-Za-z0-9_-][A-Za-z0-9._-]*$")]
    pub key: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreGetParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiStoreGetParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreGetResultEntry {
    #[serde(serialize_with = "crate::num::js")]
    #[contract(json)]
    pub value: ::serde_json::Value,
    #[contract(int, range(gt = 0))]
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ExtensionsUiStoreGetResult {
    pub entry: ::std::option::Option<ExtensionsUiStoreGetResultEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreSetParamsParams {
    #[contract(len(min = 1, max = 128), regex = "^[A-Za-z0-9_-][A-Za-z0-9._-]*$")]
    pub key: ::std::string::String,
    #[contract(check = "extensions::store_value_size")]
    #[serde(serialize_with = "crate::num::js")]
    pub value: ::serde_json::Value,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "ifRevision",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub if_revision: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreSetParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiStoreSetParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreSetResult {
    #[contract(int, range(gt = 0))]
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreDeleteParamsParams {
    #[contract(len(min = 1, max = 128), regex = "^[A-Za-z0-9_-][A-Za-z0-9._-]*$")]
    pub key: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "ifRevision",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub if_revision: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreDeleteParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiStoreDeleteParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsUiStoreDeleteResult {}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsUiStoreKeysParamsParams {
    #[contract(len(max = 128))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub prefix: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreKeysParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub params: ExtensionsUiStoreKeysParamsParams,
    #[contract(len(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origin: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiStoreKeysResultKeysItem {
    pub key: ::std::string::String,
    #[contract(int, range(gt = 0))]
    pub revision: u64,
    #[contract(int, range(min = 0))]
    pub size: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsUiStoreKeysResult {
    pub keys: ::std::vec::Vec<ExtensionsUiStoreKeysResultKeysItem>,
}

string_enum!(BridgeFrameErrorKind {
    Error = "error",
    Unhandledrejection = "unhandledrejection",
    Csp = "csp",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeFrameError {
    pub kind: BridgeFrameErrorKind,
    #[contract(len(min = 1, max = 1000))]
    pub message: ::std::string::String,
    #[contract(len(max = 500))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub source: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsUiReportFrameErrorParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub contribution: ExtensionUiContributionRef,
    #[contract(len(min = 1, max = 4096))]
    #[serde(
        rename = "filePath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub file_path: ::std::option::Option<::std::string::String>,
    pub error: BridgeFrameError,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsUiReportFrameErrorResult {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct ExtensionGrantSnapshot {
    pub network: ::std::vec::Vec<::std::string::String>,
    pub models: ::std::vec::Vec<::std::string::String>,
    pub frame: ::std::vec::Vec<::std::string::String>,
    pub accounts: ::std::vec::Vec<::std::string::String>,
    pub namespaces: crate::Record<::std::vec::Vec<::std::string::String>>,
    pub tools: ::std::vec::Vec<::std::string::String>,
    pub ui: ::std::vec::Vec<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub credentials: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsDocument {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<1>,
    #[contract(int, range(min = 0, max = 9007199254740991))]
    pub revision: u64,
    #[contract(keys(regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$", len(max = 64)))]
    pub extensions: crate::Record<ExtensionEntry>,
}

string_enum!(InstalledExtensionCredentialsOperationsItem {
    SignIn = "signIn",
    Refresh = "refresh",
    Apply = "apply",
    Revoke = "revoke",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionCredentials {
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub sha256: ::std::string::String,
    #[contract(check = "extensions::credential_operations")]
    pub operations: ::std::vec::Vec<InstalledExtensionCredentialsOperationsItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionManifestSettingsSectionsItem {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub title: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionManifestSettings {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub sections:
        ::std::option::Option<::std::vec::Vec<InstalledExtensionManifestSettingsSectionsItem>>,
    #[contract(keys(regex = "^[a-z][A-Za-z0-9]*$", len(max = 64)))]
    pub fields: crate::Record<SettingField>,
    #[contract(int, range(gt = 0))]
    pub version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AccountKindDataAuth {
    Variant0(AccountAuth),
    Variant1(#[contract(items(min = 1))] ::std::vec::Vec<AccountAuth>),
}
impl ::std::convert::From<AccountAuth> for AccountKindDataAuth {
    fn from(value: AccountAuth) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<AccountAuth>> for AccountKindDataAuth {
    fn from(value: ::std::vec::Vec<AccountAuth>) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(AccountKindDataProviderVariant1 {
    Extension = "extension",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum AccountKindDataProvider {
    Variant0(AccountOAuth2Provider),
    Variant1(AccountKindDataProviderVariant1),
}
impl ::std::convert::From<AccountOAuth2Provider> for AccountKindDataProvider {
    fn from(value: AccountOAuth2Provider) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<AccountKindDataProviderVariant1> for AccountKindDataProvider {
    fn from(value: AccountKindDataProviderVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "extensions::account_secrets")]
pub struct AccountKindData {
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[contract(regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub platform: ::std::option::Option<::std::string::String>,
    #[contract(keys(regex = "^[a-z][A-Za-z0-9]*$", len(max = 64)))]
    #[contract(check = "extensions::account_fields")]
    pub fields: crate::Record<SettingField>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub secret: ::std::option::Option<AccountSecretField>,
    #[contract(keys(regex = "^[a-z][A-Za-z0-9]*$", len(max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub secrets: ::std::option::Option<crate::Record<AccountSecretField>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub auth: ::std::option::Option<AccountKindDataAuth>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub provider: ::std::option::Option<AccountKindDataProvider>,
    #[contract(each(len(min = 1)))]
    #[serde(
        rename = "signInOrigins",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub sign_in_origins: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub origins: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub test: ::std::option::Option<crate::lit::True>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum InstalledExtensionManifestNamespacesItemEnabledBy {
    Variant0(#[contract(len(min = 1))] ::std::string::String),
    Variant1(#[contract(each(len(min = 1)))] ::std::vec::Vec<::std::string::String>),
}
impl ::std::convert::From<::std::string::String>
    for InstalledExtensionManifestNamespacesItemEnabledBy
{
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<::std::string::String>>
    for InstalledExtensionManifestNamespacesItemEnabledBy
{
    fn from(value: ::std::vec::Vec<::std::string::String>) -> Self {
        Self::Variant1(value)
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct InstalledExtensionManifestNamespacesItemRequires {
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub account: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionManifestNamespacesItemDocsItem {
    #[contract(regex = "^[a-z0-9][a-z0-9_/-]*$")]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "whenToRead")]
    pub when_to_read: ::std::string::String,
    #[contract(len(min = 1))]
    pub file: ::std::string::String,
}

string_enum!(InstalledExtensionManifestNamespacesItemMethodsValueRisk {
    None = "none",
    Read = "read",
    ExternalRead = "external_read",
    Write = "write",
    ExternalWrite = "external_write",
    Destructive = "destructive",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionManifestNamespacesItemMethodsValue {
    pub risk: InstalledExtensionManifestNamespacesItemMethodsValueRisk,
    #[serde(
        rename = "riskFromArgs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub risk_from_args: ::std::option::Option<bool>,
    #[contract(len(min = 1))]
    pub signature: ::std::string::String,
    pub parse: crate::lit::True,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub authorize: ::std::option::Option<crate::lit::True>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub resource: ::std::option::Option<crate::lit::True>,
    pub run: crate::lit::True,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionManifestNamespacesItem {
    #[contract(regex = "^[a-z][A-Za-z0-9]{0,31}$")]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "enabledBy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub enabled_by: ::std::option::Option<InstalledExtensionManifestNamespacesItemEnabledBy>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub requires: ::std::option::Option<InstalledExtensionManifestNamespacesItemRequires>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub helper: ::std::option::Option<bool>,
    pub summary: ::std::string::String,
    #[contract(items(max = 3))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub rules: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    pub types: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub docs:
        ::std::option::Option<::std::vec::Vec<InstalledExtensionManifestNamespacesItemDocsItem>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub session: ::std::option::Option<crate::lit::True>,
    #[contract(keys(regex = "^[a-z][A-Za-z0-9]*(?:\\.[a-z][A-Za-z0-9]*)*$"))]
    pub methods: crate::Record<InstalledExtensionManifestNamespacesItemMethodsValue>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub configuration: ::std::option::Option<crate::lit::True>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub availability: ::std::option::Option<crate::lit::True>,
}

string_enum!(InstalledExtensionManifestToolsItemVariant0ParametersType {
    Object = "object",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct InstalledExtensionManifestToolsItemVariant0Parameters {
    #[serde(rename = "type")]
    pub type_: InstalledExtensionManifestToolsItemVariant0ParametersType,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub properties:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub required: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(
        rename = "additionalProperties",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub additional_properties: ::std::option::Option<bool>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum InstalledExtensionManifestToolsItemVariant0EnabledBy {
    Variant0(#[contract(len(min = 1))] ::std::string::String),
    Variant1(#[contract(each(len(min = 1)))] ::std::vec::Vec<::std::string::String>),
}
impl ::std::convert::From<::std::string::String>
    for InstalledExtensionManifestToolsItemVariant0EnabledBy
{
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<::std::string::String>>
    for InstalledExtensionManifestToolsItemVariant0EnabledBy
{
    fn from(value: ::std::vec::Vec<::std::string::String>) -> Self {
        Self::Variant1(value)
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct InstalledExtensionManifestToolsItemVariant0Requires {
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub account: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionManifestToolsItemVariant0 {
    #[contract(regex = "^[a-z][a-z0-9_]{0,63}$")]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub description: ::std::string::String,
    pub parameters: InstalledExtensionManifestToolsItemVariant0Parameters,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub view: ::std::option::Option<ExtensionToolView>,
    #[serde(
        rename = "enabledBy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub enabled_by: ::std::option::Option<InstalledExtensionManifestToolsItemVariant0EnabledBy>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub requires: ::std::option::Option<InstalledExtensionManifestToolsItemVariant0Requires>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub availability: ::std::option::Option<crate::lit::True>,
    #[contract(len(min = 1))]
    pub method: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub present: ::std::option::Option<crate::lit::True>,
}

string_enum!(InstalledExtensionManifestToolsItemVariant1ParametersType {
    Object = "object",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(passthrough)]
pub struct InstalledExtensionManifestToolsItemVariant1Parameters {
    #[serde(rename = "type")]
    pub type_: InstalledExtensionManifestToolsItemVariant1ParametersType,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub properties:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub required: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[serde(
        rename = "additionalProperties",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub additional_properties: ::std::option::Option<bool>,
    #[serde(flatten)]
    #[serde(serialize_with = "crate::num::js")]
    pub extra: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum InstalledExtensionManifestToolsItemVariant1EnabledBy {
    Variant0(#[contract(len(min = 1))] ::std::string::String),
    Variant1(#[contract(each(len(min = 1)))] ::std::vec::Vec<::std::string::String>),
}
impl ::std::convert::From<::std::string::String>
    for InstalledExtensionManifestToolsItemVariant1EnabledBy
{
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<::std::string::String>>
    for InstalledExtensionManifestToolsItemVariant1EnabledBy
{
    fn from(value: ::std::vec::Vec<::std::string::String>) -> Self {
        Self::Variant1(value)
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct InstalledExtensionManifestToolsItemVariant1Requires {
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub account: ::std::option::Option<::std::string::String>,
}

string_enum!(InstalledExtensionManifestToolsItemVariant1Risk {
    None = "none",
    Read = "read",
    ExternalRead = "external_read",
    Write = "write",
    ExternalWrite = "external_write",
    Destructive = "destructive",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionManifestToolsItemVariant1 {
    #[contract(regex = "^[a-z][a-z0-9_]{0,63}$")]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub description: ::std::string::String,
    pub parameters: InstalledExtensionManifestToolsItemVariant1Parameters,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub view: ::std::option::Option<ExtensionToolView>,
    #[serde(
        rename = "enabledBy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub enabled_by: ::std::option::Option<InstalledExtensionManifestToolsItemVariant1EnabledBy>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub requires: ::std::option::Option<InstalledExtensionManifestToolsItemVariant1Requires>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub availability: ::std::option::Option<crate::lit::True>,
    pub risk: InstalledExtensionManifestToolsItemVariant1Risk,
    pub parse: crate::lit::True,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub authorize: ::std::option::Option<crate::lit::True>,
    pub run: crate::lit::True,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub present: ::std::option::Option<crate::lit::True>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum InstalledExtensionManifestToolsItem {
    Variant0(InstalledExtensionManifestToolsItemVariant0),
    Variant1(InstalledExtensionManifestToolsItemVariant1),
}
impl ::std::convert::From<InstalledExtensionManifestToolsItemVariant0>
    for InstalledExtensionManifestToolsItem
{
    fn from(value: InstalledExtensionManifestToolsItemVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<InstalledExtensionManifestToolsItemVariant1>
    for InstalledExtensionManifestToolsItem
{
    fn from(value: InstalledExtensionManifestToolsItemVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct InstalledExtensionUiPreviewsItemMatch {
    #[contract(
        items(min = 1, max = 32),
        each(
            regex = r#"^\.[a-z0-9][a-z0-9_-]*(?:\.[a-z0-9][a-z0-9_-]*)*$"#,
            message = "must look like .csv",
            len(max = 32)
        )
    )]
    pub extensions: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "extensions::preview_entry")]
pub struct InstalledExtensionUiPreviewsItem {
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 64))]
    pub label: ::std::string::String,
    #[serde(rename = "match")]
    pub match_: InstalledExtensionUiPreviewsItemMatch,
    pub edit: PreviewEditMode,
    pub entry: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "extensions::page_entry")]
pub struct InstalledExtensionUiPagesItem {
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 64))]
    pub label: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    pub icon: ::std::string::String,
    pub entry: ::std::string::String,
    #[serde(rename = "newMenu", default = "crate::defaults::d72")]
    pub new_menu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "extensions::panel_entry")]
pub struct InstalledExtensionUiPanelsItem {
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 64))]
    pub label: ::std::string::String,
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    pub icon: ::std::string::String,
    pub entry: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "extensions::theme_path")]
pub struct InstalledExtensionUiThemesItem {
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 64))]
    pub label: ::std::string::String,
    pub kind: BridgeThemeKind,
    pub file: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct InstalledExtensionUi {
    #[contract(items(max = 16), check = "extensions::unique_ids")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub previews: ::std::option::Option<::std::vec::Vec<InstalledExtensionUiPreviewsItem>>,
    #[contract(items(max = 16), check = "extensions::unique_ids")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pages: ::std::option::Option<::std::vec::Vec<InstalledExtensionUiPagesItem>>,
    #[contract(items(max = 16), check = "extensions::unique_ids")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub panels: ::std::option::Option<::std::vec::Vec<InstalledExtensionUiPanelsItem>>,
    #[contract(items(max = 16), check = "extensions::unique_ids")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub themes: ::std::option::Option<::std::vec::Vec<InstalledExtensionUiThemesItem>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct InstalledExtensionManifest {
    #[contract(len(max = 64), regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    pub description: ::std::string::String,
    #[contract(len(min = 1))]
    pub icon: ::std::string::String,
    #[serde(rename = "enabledByDefault")]
    pub enabled_by_default: bool,
    pub settings: InstalledExtensionManifestSettings,
    #[contract(keys(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub accounts: ::std::option::Option<crate::Record<AccountKindData>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub uses: ::std::option::Option<::std::vec::Vec<PlatformUse>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub permissions: ::std::option::Option<ExtensionPermissions>,
    pub namespaces: ::std::vec::Vec<InstalledExtensionManifestNamespacesItem>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tools: ::std::option::Option<::std::vec::Vec<InstalledExtensionManifestToolsItem>>,
    #[contract(regex = r#"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$"#)]
    pub version: ::std::string::String,
    #[contract(regex = r#"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$"#)]
    #[serde(rename = "sdkVersion")]
    pub sdk_version: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub ui: ::std::option::Option<InstalledExtensionUi>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub credentials: ::std::option::Option<InstalledExtensionCredentials>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ThemeFileTokens {
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub background: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub foreground: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub primary: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub success: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub warning: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub info: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    pub destructive: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "destructive-solid")]
    pub destructive_solid: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-variable")]
    pub syntax_variable: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-punctuation")]
    pub syntax_punctuation: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-comment")]
    pub syntax_comment: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-keyword")]
    pub syntax_keyword: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-string")]
    pub syntax_string: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-number")]
    pub syntax_number: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-function")]
    pub syntax_function: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-type")]
    pub syntax_type: ::std::string::String,
    #[contract(len(max = 100), check = "extensions::theme_color")]
    #[serde(rename = "syntax-property")]
    pub syntax_property: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ThemeFile {
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 64))]
    pub label: ::std::string::String,
    pub kind: BridgeThemeKind,
    pub tokens: ThemeFileTokens,
}

string_enum!(BridgeErrorCode {
    InvalidRequest = "invalid_request",
    NotAllowed = "not_allowed",
    UnknownMethod = "unknown_method",
    NotFound = "not_found",
    TooLarge = "too_large",
    Cancelled = "cancelled",
    BackendError = "backend_error",
    Conflict = "conflict",
    Failed = "failed",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeError {
    pub code: BridgeErrorCode,
    #[contract(len(max = 2000))]
    pub message: ::std::string::String,
}

string_enum!(BridgeEventType {
    Event = "event",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeEvent {
    #[serde(rename = "nerveBridge")]
    pub nerve_bridge: crate::lit::Int<1>,
    #[serde(rename = "type")]
    pub type_: BridgeEventType,
    #[contract(len(min = 1, max = 64))]
    pub event: ::std::string::String,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub data: ::std::option::Option<::serde_json::Value>,
}

string_enum!(BridgeFrameErrorMessageType {
    FrameError = "frameError",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeFrameErrorMessage {
    #[serde(rename = "nerveBridge")]
    pub nerve_bridge: crate::lit::Int<1>,
    #[serde(rename = "type")]
    pub type_: BridgeFrameErrorMessageType,
    pub error: BridgeFrameError,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum BridgeFrameMessage {
    #[contract(strict)]
    #[contract(tag_at = 1)]
    #[serde(rename = "ready")]
    Ready {
        #[serde(rename = "nerveBridge")]
        nerve_bridge: crate::lit::Int<1>,
    },
    #[contract(strict)]
    #[contract(tag_at = 1)]
    #[serde(rename = "request")]
    Request {
        #[serde(rename = "nerveBridge")]
        nerve_bridge: crate::lit::Int<1>,
        #[contract(len(min = 1, max = 64))]
        id: ::std::string::String,
        #[contract(len(min = 1, max = 64))]
        method: ::std::string::String,
        #[serde(
            default,
            deserialize_with = "crate::presence",
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        #[serde(serialize_with = "crate::num::js")]
        params: ::std::option::Option<::serde_json::Value>,
    },
    #[contract(strict)]
    #[contract(tag_at = 1)]
    #[serde(rename = "frameError")]
    FrameError {
        #[serde(rename = "nerveBridge")]
        nerve_bridge: crate::lit::Int<1>,
        error: BridgeFrameError,
    },
}

string_enum!(BridgeInitType {
    Init = "init",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeInitContribution {
    pub kind: BridgeContributionKind,
    #[contract(
        len(max = 64),
        regex = "^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$",
        message = "must be kebab-case"
    )]
    pub id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub edit: ::std::option::Option<PreviewEditMode>,
}

string_enum!(BridgeMode {
    Preview = "preview",
    Edit = "edit",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeInit {
    #[serde(rename = "nerveBridge")]
    pub nerve_bridge: crate::lit::Int<1>,
    #[serde(rename = "type")]
    pub type_: BridgeInitType,
    pub contribution: BridgeInitContribution,
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub mode: BridgeMode,
    #[serde(rename = "themeKind")]
    pub theme_kind: BridgeThemeKind,
    #[contract(len(max = 8192))]
    #[serde(rename = "tokensCss")]
    pub tokens_css: ::std::string::String,
    #[contract(len(min = 1, max = 2048))]
    #[serde(rename = "baseCssUrl")]
    pub base_css_url: ::std::string::String,
    #[serde(
        rename = "pageParams",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub page_params: ::std::option::Option<::serde_json::Value>,
}

string_enum!(BridgeResponseVariant0Type {
    Response = "response",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeResponseVariant0 {
    #[serde(rename = "nerveBridge")]
    pub nerve_bridge: crate::lit::Int<1>,
    #[serde(rename = "type")]
    pub type_: BridgeResponseVariant0Type,
    #[contract(len(min = 1, max = 64))]
    pub id: ::std::string::String,
    pub ok: crate::lit::True,
    #[serde(serialize_with = "crate::num::js")]
    pub result: ::serde_json::Value,
}

string_enum!(BridgeResponseVariant1Type {
    Response = "response",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeResponseVariant1 {
    #[serde(rename = "nerveBridge")]
    pub nerve_bridge: crate::lit::Int<1>,
    #[serde(rename = "type")]
    pub type_: BridgeResponseVariant1Type,
    #[contract(len(min = 1, max = 64))]
    pub id: ::std::string::String,
    pub ok: crate::lit::False,
    pub error: BridgeError,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "ok")]
pub enum BridgeResponse {
    Variant0(BridgeResponseVariant0),
    Variant1(BridgeResponseVariant1),
}
impl ::std::convert::From<BridgeResponseVariant0> for BridgeResponse {
    fn from(value: BridgeResponseVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<BridgeResponseVariant1> for BridgeResponse {
    fn from(value: BridgeResponseVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum BridgeHostMessage {
    Variant0(BridgeInit),
    Variant1(BridgeResponse),
    Variant2(BridgeEvent),
}
impl ::std::convert::From<BridgeInit> for BridgeHostMessage {
    fn from(value: BridgeInit) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<BridgeResponse> for BridgeHostMessage {
    fn from(value: BridgeResponse) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<BridgeEvent> for BridgeHostMessage {
    fn from(value: BridgeEvent) -> Self {
        Self::Variant2(value)
    }
}

string_enum!(BridgeReadyType {
    Ready = "ready",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeReady {
    #[serde(rename = "nerveBridge")]
    pub nerve_bridge: crate::lit::Int<1>,
    #[serde(rename = "type")]
    pub type_: BridgeReadyType,
}

string_enum!(BridgeRequestType {
    Request = "request",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct BridgeRequest {
    #[serde(rename = "nerveBridge")]
    pub nerve_bridge: crate::lit::Int<1>,
    #[serde(rename = "type")]
    pub type_: BridgeRequestType,
    #[contract(len(min = 1, max = 64))]
    pub id: ::std::string::String,
    #[contract(len(min = 1, max = 64))]
    pub method: ::std::string::String,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub params: ::std::option::Option<::serde_json::Value>,
}

pub type ExtensionsUiThemesResult = ExtensionUiThemes;

pub type ExtensionsResetResult = ExtensionsSaveResult;
