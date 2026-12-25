#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(ToolRisk {
    Read = "read",
    WorkspaceWrite = "workspace_write",
    ExternalWrite = "external_write",
    Command = "command",
    ExternalRead = "external_read",
    Secret = "secret",
    Destructive = "destructive",
    AgentSpawn = "agent_spawn",
    Deployment = "deployment",
    Interaction = "interaction",
});

string_enum!(PermissionExceptionEffect {
    Allow = "allow",
    Deny = "deny",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(check = "permissions::exception")]
pub struct PermissionException {
    #[contract(len(max = 128), starts_with = "exception_")]
    pub id: ::std::string::String,
    #[contract(check = "permissions::exception_tool")]
    #[serde(serialize_with = "crate::num::js")]
    pub tool: ::serde_json::Value,
    pub effect: PermissionExceptionEffect,
    #[contract(trim, len(min = 1, max = 1024))]
    pub rule: ::std::string::String,
}

string_enum!(PermissionRuleSetSource {
    Builtin = "builtin",
    User = "user",
});

string_enum!(RuleEnforcement {
    Overridable = "overridable",
    Guardrail = "guardrail",
});

string_enum!(ToolKind {
    Filesystem = "filesystem",
    Command = "command",
    Code = "code",
    ExternalRead = "external_read",
    Interaction = "interaction",
    Orchestration = "orchestration",
    Deployment = "deployment",
    Integration = "integration",
    Other = "other",
});

string_enum!(StaticToolRisk {
    Read = "read",
    Write = "write",
    ExternalRead = "external_read",
    ExternalWrite = "external_write",
    Secret = "secret",
    Destructive = "destructive",
    Deployment = "deployment",
    AgentSpawn = "agent_spawn",
    Interaction = "interaction",
    Unknown = "unknown",
});

string_enum!(PermissionRuleFilterPrimaryArgumentVariant0Operator {
    Equals = "equals",
    NotEquals = "not_equals",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ComparableValueVariant0 {
    Variant0(#[contract(len(max = 8192))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ComparableValueVariant0 {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ComparableValueVariant0 {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ComparableValueVariant0 {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ComparableValueVariant1Item {
    Variant0(#[contract(len(max = 8192))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ComparableValueVariant1Item {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ComparableValueVariant1Item {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ComparableValueVariant1Item {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ComparableValue {
    Variant0(ComparableValueVariant0),
    Variant1(#[contract(items(max = 256))] ::std::vec::Vec<ComparableValueVariant1Item>),
}
impl ::std::convert::From<ComparableValueVariant0> for ComparableValue {
    fn from(value: ComparableValueVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::vec::Vec<ComparableValueVariant1Item>> for ComparableValue {
    fn from(value: ::std::vec::Vec<ComparableValueVariant1Item>) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleFilterPrimaryArgumentVariant0 {
    pub operator: PermissionRuleFilterPrimaryArgumentVariant0Operator,
    pub value: ComparableValue,
}

string_enum!(PermissionRuleFilterPrimaryArgumentVariant1Operator {
    In = "in",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum PermissionRuleFilterPrimaryArgumentVariant1ValueItem {
    Variant0(#[contract(len(max = 8192))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String>
    for PermissionRuleFilterPrimaryArgumentVariant1ValueItem
{
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for PermissionRuleFilterPrimaryArgumentVariant1ValueItem {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for PermissionRuleFilterPrimaryArgumentVariant1ValueItem {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleFilterPrimaryArgumentVariant1 {
    pub operator: PermissionRuleFilterPrimaryArgumentVariant1Operator,
    #[contract(items(min = 1, max = 256))]
    pub value: ::std::vec::Vec<PermissionRuleFilterPrimaryArgumentVariant1ValueItem>,
}

string_enum!(PermissionRuleFilterPrimaryArgumentVariant2Operator {
    Glob = "glob",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleFilterPrimaryArgumentVariant2 {
    pub operator: PermissionRuleFilterPrimaryArgumentVariant2Operator,
    #[contract(len(max = 8192))]
    pub value: ::std::string::String,
}

string_enum!(PermissionRuleFilterPrimaryArgumentVariant3Operator {
    Exists = "exists",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleFilterPrimaryArgumentVariant3 {
    pub operator: PermissionRuleFilterPrimaryArgumentVariant3Operator,
    pub value: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum PermissionRuleFilterPrimaryArgument {
    Variant0(PermissionRuleFilterPrimaryArgumentVariant0),
    Variant1(PermissionRuleFilterPrimaryArgumentVariant1),
    Variant2(PermissionRuleFilterPrimaryArgumentVariant2),
    Variant3(PermissionRuleFilterPrimaryArgumentVariant3),
}
impl ::std::convert::From<PermissionRuleFilterPrimaryArgumentVariant0>
    for PermissionRuleFilterPrimaryArgument
{
    fn from(value: PermissionRuleFilterPrimaryArgumentVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<PermissionRuleFilterPrimaryArgumentVariant1>
    for PermissionRuleFilterPrimaryArgument
{
    fn from(value: PermissionRuleFilterPrimaryArgumentVariant1) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<PermissionRuleFilterPrimaryArgumentVariant2>
    for PermissionRuleFilterPrimaryArgument
{
    fn from(value: PermissionRuleFilterPrimaryArgumentVariant2) -> Self {
        Self::Variant2(value)
    }
}
impl ::std::convert::From<PermissionRuleFilterPrimaryArgumentVariant3>
    for PermissionRuleFilterPrimaryArgument
{
    fn from(value: PermissionRuleFilterPrimaryArgumentVariant3) -> Self {
        Self::Variant3(value)
    }
}

string_enum!(PermissionTargetKind {
    Path = "path",
    Url = "url",
    Agent = "agent",
    Resource = "resource",
    WholeTool = "whole_tool",
});

string_enum!(PermissionRuleFilterPrimaryTargetAccess {
    Read = "read",
    Write = "write",
});

string_enum!(PermissionRuleFilterPrimaryTargetScope {
    Exact = "exact",
    Tree = "tree",
});

string_enum!(PermissionRuleFilterPrimaryTargetRoot {
    Project = "project",
    NerveHome = "nerve_home",
    NerveData = "nerve_data",
    Plans = "plans",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "permissions::target_matcher")]
pub struct PermissionRuleFilterPrimaryTarget {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub kind: ::std::option::Option<PermissionTargetKind>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub access: ::std::option::Option<PermissionRuleFilterPrimaryTargetAccess>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub scope: ::std::option::Option<PermissionRuleFilterPrimaryTargetScope>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub root: ::std::option::Option<PermissionRuleFilterPrimaryTargetRoot>,
    #[contract(len(max = 8192), check = "permissions::target_pattern")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pattern: ::std::option::Option<::std::string::String>,
}

string_enum!(PermissionRuleFilterTargetsQuantifier {
    Any = "any",
    All = "all",
});

string_enum!(TargetMatcherAccess {
    Read = "read",
    Write = "write",
});

string_enum!(TargetMatcherScope {
    Exact = "exact",
    Tree = "tree",
});

string_enum!(TargetMatcherRoot {
    Project = "project",
    NerveHome = "nerve_home",
    NerveData = "nerve_data",
    Plans = "plans",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict, check = "permissions::target_matcher")]
pub struct TargetMatcher {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub kind: ::std::option::Option<PermissionTargetKind>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub access: ::std::option::Option<TargetMatcherAccess>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub scope: ::std::option::Option<TargetMatcherScope>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub root: ::std::option::Option<TargetMatcherRoot>,
    #[contract(len(max = 8192), check = "permissions::target_pattern")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pattern: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleFilterTargets {
    pub quantifier: PermissionRuleFilterTargetsQuantifier,
    pub matcher: TargetMatcher,
}

string_enum!(ArgumentMatcherVariant0Operator {
    Equals = "equals",
    NotEquals = "not_equals",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ArgumentMatcherVariant0 {
    #[contract(
        len(min = 6, max = 512),
        regex = r#"^args\.[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*$"#
    )]
    pub path: ::std::string::String,
    pub operator: ArgumentMatcherVariant0Operator,
    pub value: ComparableValue,
}

string_enum!(ArgumentMatcherVariant1Operator {
    In = "in",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ArgumentMatcherVariant1ValueItem {
    Variant0(#[contract(len(max = 8192))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ArgumentMatcherVariant1ValueItem {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ArgumentMatcherVariant1ValueItem {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ArgumentMatcherVariant1ValueItem {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ArgumentMatcherVariant1 {
    #[contract(
        len(min = 6, max = 512),
        regex = r#"^args\.[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*$"#
    )]
    pub path: ::std::string::String,
    pub operator: ArgumentMatcherVariant1Operator,
    #[contract(items(min = 1, max = 256))]
    pub value: ::std::vec::Vec<ArgumentMatcherVariant1ValueItem>,
}

string_enum!(ArgumentMatcherVariant2Operator {
    Glob = "glob",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ArgumentMatcherVariant2 {
    #[contract(
        len(min = 6, max = 512),
        regex = r#"^args\.[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*$"#
    )]
    pub path: ::std::string::String,
    pub operator: ArgumentMatcherVariant2Operator,
    #[contract(len(max = 8192))]
    pub value: ::std::string::String,
}

string_enum!(ArgumentMatcherVariant3Operator {
    Exists = "exists",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ArgumentMatcherVariant3 {
    #[contract(
        len(min = 6, max = 512),
        regex = r#"^args\.[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*$"#
    )]
    pub path: ::std::string::String,
    pub operator: ArgumentMatcherVariant3Operator,
    pub value: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "operator")]
pub enum ArgumentMatcher {
    Variant0(ArgumentMatcherVariant0),
    Variant1(ArgumentMatcherVariant1),
    Variant2(ArgumentMatcherVariant2),
    Variant3(ArgumentMatcherVariant3),
}
impl ::std::convert::From<ArgumentMatcherVariant0> for ArgumentMatcher {
    fn from(value: ArgumentMatcherVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ArgumentMatcherVariant1> for ArgumentMatcher {
    fn from(value: ArgumentMatcherVariant1) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<ArgumentMatcherVariant2> for ArgumentMatcher {
    fn from(value: ArgumentMatcherVariant2) -> Self {
        Self::Variant2(value)
    }
}
impl ::std::convert::From<ArgumentMatcherVariant3> for ArgumentMatcher {
    fn from(value: ArgumentMatcherVariant3) -> Self {
        Self::Variant3(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct PermissionRuleFilter {
    #[contract(items(min = 1, max = 256), each(trim, len(min = 1, max = 256)))]
    #[serde(
        rename = "toolNames",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_names: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(items(min = 1, max = 16))]
    #[serde(
        rename = "toolKinds",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_kinds: ::std::option::Option<::std::vec::Vec<ToolKind>>,
    #[contract(items(min = 1, max = 256), each(trim, len(min = 1, max = 256)))]
    #[serde(
        rename = "toolGroups",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub tool_groups: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(items(min = 1, max = 16))]
    #[serde(
        rename = "baseRisks",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_risks: ::std::option::Option<::std::vec::Vec<StaticToolRisk>>,
    #[serde(
        rename = "primaryArgument",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub primary_argument: ::std::option::Option<PermissionRuleFilterPrimaryArgument>,
    #[serde(
        rename = "primaryTarget",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub primary_target: ::std::option::Option<PermissionRuleFilterPrimaryTarget>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub targets: ::std::option::Option<PermissionRuleFilterTargets>,
    #[contract(items(min = 1, max = 64))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub arguments: ::std::option::Option<::std::vec::Vec<ArgumentMatcher>>,
}

string_enum!(PermissionDecision {
    Allow = "allow",
    Prompt = "prompt",
    Deny = "deny",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "permissions::rule")]
pub struct PermissionRule {
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    pub id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    pub enabled: bool,
    #[contract(int, range(min = -1000, max = 1000))]
    pub priority: i64,
    pub enforcement: RuleEnforcement,
    pub when: PermissionRuleFilter,
    pub decision: PermissionDecision,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "permissions::rule_set")]
pub struct PermissionRuleSet {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<1>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    pub id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 128))]
    pub name: ::std::string::String,
    #[contract(trim, len(min = 1, max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    pub source: PermissionRuleSetSource,
    pub enabled: bool,
    #[contract(items(min = 1, max = 256))]
    pub rules: ::std::vec::Vec<PermissionRule>,
}

string_enum!(PermissionRuleKind {
    PathGlob = "path_glob",
    CommandGlob = "command_glob",
    UrlGlob = "url_glob",
    Tool = "tool",
});

string_enum!(DurablePermission {
    Never = "never",
    Tool = "tool",
    Target = "target",
});

string_enum!(RuleSetSource {
    Builtin = "builtin",
    User = "user",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleSetWithRules {
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    pub id: ::std::string::String,
    #[contract(len(min = 1, max = 128))]
    pub name: ::std::string::String,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    pub source: RuleSetSource,
    pub enabled: bool,
    pub available: bool,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub diagnostic: ::std::option::Option<::std::string::String>,
    #[contract(items(max = 256))]
    pub rules: ::std::vec::Vec<PermissionRule>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "permissions::overlay")]
pub struct PermissionOverlay {
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(rename = "ruleSetId")]
    pub rule_set_id: ::std::string::String,
    #[contract(items(max = 256))]
    pub rules: ::std::vec::Vec<PermissionRule>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict, check = "permissions::overlay_document")]
pub struct PermissionOverlayDocument {
    #[serde(rename = "schemaVersion")]
    pub schema_version: crate::lit::Int<2>,
    #[contract(items(max = 256))]
    pub overlays: ::std::vec::Vec<PermissionOverlay>,
}

string_enum!(ProjectPermissionTrustStatus {
    Missing = "missing",
    Invalid = "invalid",
    NeedsReview = "needs_review",
    Trusted = "trusted",
    Declined = "declined",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProjectPermissionTrust {
    pub status: ProjectPermissionTrustStatus,
    #[contract(regex = "^sha256:[a-f0-9]{64}$")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub digest: ::std::option::Option<::std::string::String>,
    #[contract(regex = "^sha256:[a-f0-9]{64}$")]
    #[serde(
        rename = "trustedDigest",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trusted_digest: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(
        rename = "trustedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trusted_at: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionConfigurationGetResult {
    #[contract(items(max = 256))]
    #[serde(rename = "ruleSets")]
    pub rule_sets: ::std::vec::Vec<PermissionRuleSetWithRules>,
    #[serde(rename = "userOverlays")]
    pub user_overlays: PermissionOverlayDocument,
    #[serde(rename = "projectOverlays")]
    pub project_overlays: PermissionOverlayDocument,
    #[serde(
        rename = "conversationOverlays",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_overlays: ::std::option::Option<PermissionOverlayDocument>,
    #[serde(rename = "projectTrust")]
    pub project_trust: ProjectPermissionTrust,
    #[contract(items(max = 256), each(len(max = 4096)))]
    pub diagnostics: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct IgnoredPermissionSource {
    pub origin: ConversationScope,
    #[contract(len(min = 1, max = 4096))]
    pub path: ::std::string::String,
    #[contract(len(min = 1, max = 4096))]
    pub reason: ::std::string::String,
}

string_enum!(PathRoot {
    Project = "project",
    NerveHome = "nerve_home",
    NerveData = "nerve_data",
    Plans = "plans",
});

string_enum!(PermissionTargetVariant0Kind {
    Path = "path",
});

string_enum!(PermissionTargetVariant0Access {
    Read = "read",
    Write = "write",
});

string_enum!(PermissionTargetVariant0Scope {
    Exact = "exact",
    Tree = "tree",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionTargetVariant0 {
    pub kind: PermissionTargetVariant0Kind,
    pub access: PermissionTargetVariant0Access,
    pub scope: PermissionTargetVariant0Scope,
    pub root: PathRoot,
    #[contract(len(max = 4096), check = "permissions::relative_path")]
    #[serde(rename = "relativePath")]
    pub relative_path: ::std::string::String,
}

string_enum!(PermissionTargetVariant1Kind {
    Path = "path",
});

string_enum!(PermissionTargetVariant1Access {
    Read = "read",
    Write = "write",
});

string_enum!(PermissionTargetVariant1Scope {
    Exact = "exact",
    Tree = "tree",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionTargetVariant1 {
    pub kind: PermissionTargetVariant1Kind,
    pub access: PermissionTargetVariant1Access,
    pub scope: PermissionTargetVariant1Scope,
    #[contract(len(min = 1, max = 32768), check = "permissions::absolute_path")]
    #[serde(rename = "absolutePath")]
    pub absolute_path: ::std::string::String,
}

string_enum!(PermissionTargetVariant2Kind {
    Url = "url",
});

string_enum!(PermissionTargetVariant2Access {
    Read = "read",
    Write = "write",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionTargetVariant2 {
    pub kind: PermissionTargetVariant2Kind,
    #[contract(len(max = 8192), url)]
    #[serde(rename = "normalizedUrl")]
    pub normalized_url: ::std::string::String,
    pub access: PermissionTargetVariant2Access,
}

string_enum!(PermissionTargetVariant3Kind {
    Agent = "agent",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionTargetVariant3 {
    pub kind: PermissionTargetVariant3Kind,
    #[contract(trim, len(min = 1, max = 256))]
    #[serde(rename = "agentId")]
    pub agent_id: ::std::string::String,
}

string_enum!(PermissionTargetVariant4Kind {
    Resource = "resource",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionTargetVariant4 {
    pub kind: PermissionTargetVariant4Kind,
    #[contract(trim, len(min = 1, max = 2048))]
    pub value: ::std::string::String,
}

string_enum!(PermissionTargetVariant5Kind {
    WholeTool = "whole_tool",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionTargetVariant5 {
    pub kind: PermissionTargetVariant5Kind,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "kind")]
pub enum PermissionTarget {
    Variant0(PermissionTargetVariant0),
    Variant1(PermissionTargetVariant1),
    Variant2(PermissionTargetVariant2),
    Variant3(PermissionTargetVariant3),
    Variant4(PermissionTargetVariant4),
    Variant5(PermissionTargetVariant5),
}
impl ::std::convert::From<PermissionTargetVariant0> for PermissionTarget {
    fn from(value: PermissionTargetVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<PermissionTargetVariant1> for PermissionTarget {
    fn from(value: PermissionTargetVariant1) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<PermissionTargetVariant2> for PermissionTarget {
    fn from(value: PermissionTargetVariant2) -> Self {
        Self::Variant2(value)
    }
}
impl ::std::convert::From<PermissionTargetVariant3> for PermissionTarget {
    fn from(value: PermissionTargetVariant3) -> Self {
        Self::Variant3(value)
    }
}
impl ::std::convert::From<PermissionTargetVariant4> for PermissionTarget {
    fn from(value: PermissionTargetVariant4) -> Self {
        Self::Variant4(value)
    }
}
impl ::std::convert::From<PermissionTargetVariant5> for PermissionTarget {
    fn from(value: PermissionTargetVariant5) -> Self {
        Self::Variant5(value)
    }
}

string_enum!(PermissionRuleOrigin {
    Baseline = "baseline",
    RuleSet = "rule_set",
    User = "user",
    Project = "project",
    Conversation = "conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct RulePrecedence {
    #[contract(int, range(min = 0, max = 1))]
    #[serde(rename = "enforcementRank")]
    pub enforcement_rank: u64,
    #[contract(int, range(min = 0, max = 4))]
    #[serde(rename = "scopeRank")]
    pub scope_rank: u64,
    #[contract(int, range(min = -1000, max = 1000))]
    pub priority: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionEvaluationResult {
    pub decision: PermissionDecision,
    #[contract(len(min = 1, max = 4096))]
    pub reason: ::std::string::String,
    #[serde(rename = "baseRisk")]
    pub base_risk: StaticToolRisk,
    #[contract(items(max = 128))]
    #[serde(rename = "normalizedTargets")]
    pub normalized_targets: ::std::vec::Vec<PermissionTarget>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(rename = "winningRuleId")]
    pub winning_rule_id: ::std::string::String,
    #[serde(rename = "winningRule")]
    pub winning_rule: PermissionRule,
    #[serde(rename = "winningRuleOrigin")]
    pub winning_rule_origin: PermissionRuleOrigin,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(rename = "winningRuleSetId")]
    pub winning_rule_set_id: ::std::string::String,
    #[serde(rename = "winningRuleEnforcement")]
    pub winning_rule_enforcement: RuleEnforcement,
    #[serde(rename = "winningRulePrecedence")]
    pub winning_rule_precedence: RulePrecedence,
    #[contract(
        items(min = 1, max = 16),
        each(
            trim,
            regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$",
            len(min = 1, max = 128)
        )
    )]
    #[serde(rename = "activeRuleSetIds")]
    pub active_rule_set_ids: ::std::vec::Vec<::std::string::String>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(rename = "selectedRuleSetId")]
    pub selected_rule_set_id: ::std::string::String,
    #[contract(items(max = 16))]
    #[serde(rename = "ignoredOverlays")]
    pub ignored_overlays: ::std::vec::Vec<IgnoredPermissionSource>,
    #[contract(regex = "^sha256:[a-f0-9]{64}$")]
    #[serde(rename = "policySnapshotHash")]
    pub policy_snapshot_hash: ::std::string::String,
    #[contract(items(max = 16))]
    #[serde(rename = "suggestedRules")]
    pub suggested_rules: ::std::vec::Vec<PermissionRule>,
}

string_enum!(PermissionOverlayOrigin {
    User = "user",
    Project = "project",
    Conversation = "conversation",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleSetSummary {
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    pub id: ::std::string::String,
    #[contract(len(min = 1, max = 128))]
    pub name: ::std::string::String,
    #[contract(len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    pub source: RuleSetSource,
    pub enabled: bool,
    pub available: bool,
    #[contract(len(max = 4096))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub diagnostic: ::std::option::Option<::std::string::String>,
}

string_enum!(ValueMatcherVariant0Operator {
    Equals = "equals",
    NotEquals = "not_equals",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ValueMatcherVariant0 {
    pub operator: ValueMatcherVariant0Operator,
    pub value: ComparableValue,
}

string_enum!(ValueMatcherVariant1Operator {
    In = "in",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ValueMatcherVariant1ValueItem {
    Variant0(#[contract(len(max = 8192))] ::std::string::String),
    #[serde(serialize_with = "crate::num::f64")]
    Variant1(f64),
    Variant2(bool),
}
impl ::std::convert::From<::std::string::String> for ValueMatcherVariant1ValueItem {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<f64> for ValueMatcherVariant1ValueItem {
    fn from(value: f64) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<bool> for ValueMatcherVariant1ValueItem {
    fn from(value: bool) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ValueMatcherVariant1 {
    pub operator: ValueMatcherVariant1Operator,
    #[contract(items(min = 1, max = 256))]
    pub value: ::std::vec::Vec<ValueMatcherVariant1ValueItem>,
}

string_enum!(ValueMatcherVariant2Operator {
    Glob = "glob",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ValueMatcherVariant2 {
    pub operator: ValueMatcherVariant2Operator,
    #[contract(len(max = 8192))]
    pub value: ::std::string::String,
}

string_enum!(ValueMatcherVariant3Operator {
    Exists = "exists",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ValueMatcherVariant3 {
    pub operator: ValueMatcherVariant3Operator,
    pub value: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "operator")]
pub enum ValueMatcher {
    Variant0(ValueMatcherVariant0),
    Variant1(ValueMatcherVariant1),
    Variant2(ValueMatcherVariant2),
    Variant3(ValueMatcherVariant3),
}
impl ::std::convert::From<ValueMatcherVariant0> for ValueMatcher {
    fn from(value: ValueMatcherVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ValueMatcherVariant1> for ValueMatcher {
    fn from(value: ValueMatcherVariant1) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<ValueMatcherVariant2> for ValueMatcher {
    fn from(value: ValueMatcherVariant2) -> Self {
        Self::Variant2(value)
    }
}
impl ::std::convert::From<ValueMatcherVariant3> for ValueMatcher {
    fn from(value: ValueMatcherVariant3) -> Self {
        Self::Variant3(value)
    }
}

pub type PermissionRuleSaveResult = PermissionConfigurationGetResult;

pub type PermissionRuleDeleteResult = PermissionConfigurationGetResult;
