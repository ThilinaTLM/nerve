//! The traits this crate calls. `nerve-server` holds the adapters.
//!
//! A `generation` method is read inside database jobs: it must only read memory, and it
//! must already be raised when the operation that changed the data returns.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::{
    ExtensionEntry, LeadSettingsOverrides, McpGrantSnapshot, ModelSelection, PermissionOverlay,
    PermissionRule, PermissionRuleSet, Supervision, ThinkingLevel, ToolRisk,
};
use serde_json::Value;

/// A failure reported by an adapter; the message is what the user or model reads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PortError(pub String);

pub type PortResult<T> = Result<T, PortError>;

// Projects and conversations (`nerve-core`).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRef {
    pub id: String,
    pub directory: String,
}

/// The projects, from memory.
pub trait ProjectLookup: Send + Sync {
    fn project(&self, id: &str) -> Option<ProjectRef>;
    fn projects(&self) -> Vec<ProjectRef>;
    /// Raised by every committed project create, update and delete.
    fn generation(&self) -> u64;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationRef {
    pub project_id: String,
    /// Present for a child conversation.
    pub parent_id: Option<String>,
}

#[async_trait]
pub trait ConversationFacts: Send + Sync {
    async fn conversation(&self, id: &str) -> PortResult<Option<ConversationRef>>;
    /// From memory; changes when the change commits.
    fn working_directory(&self, id: &str) -> Option<String>;
    async fn children(&self, id: &str) -> PortResult<Vec<String>>;
}

// Models (`nerve-pi`).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    pub selection: ModelSelection,
    /// What pi's `getSupportedThinkingLevels` answers for the model.
    pub thinking_levels: Vec<ThinkingLevel>,
}

pub trait ModelCatalog: Send + Sync {
    /// The resolved models: custom, built-in and development ones.
    fn models(&self) -> Arc<Vec<ModelChoice>>;
    /// Raised by provider configuration and credential changes.
    fn generation(&self) -> u64;
}

// Tools (`nerve-tools` and `nerve-extensions`).

/// A tool as a request advertises it (the engine's `ToolSpec`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub label: String,
    pub description: String,
    /// The argument schema, key order as the model receives it.
    pub parameters: Value,
    /// The contributing extension; `None` for built-in and core tools.
    pub extension_id: Option<String>,
}

/// The permission facts of a tool, for warnings and `configuration.*`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolFacts {
    pub name: String,
    pub kind: String,
    pub groups: Vec<String>,
    pub base_risk: String,
    pub primary_arguments: Vec<String>,
    pub target_kinds: Vec<String>,
    pub extension_id: Option<String>,
}

pub struct BuiltinToolsInput<'a> {
    pub project_dir: &'a Path,
    pub conversation_id: Option<&'a str>,
    /// Effective settings; `bash` is rebuilt from them.
    pub settings: &'a LeadSettingsOverrides,
}

#[async_trait]
pub trait BuiltinTools: Send + Sync {
    /// Built-in and extension tools in catalog order (`ToolCatalog` definitions).
    async fn definitions(&self, input: BuiltinToolsInput<'_>) -> PortResult<Vec<ToolSpec>>;
    /// Every known tool name: core, built-in and loaded extension tools.
    fn known_tools(&self, project_dir: Option<&Path>) -> Vec<ToolFacts>;
}

pub struct TurnToolsInput<'a> {
    pub project_dir: &'a Path,
    /// Absent for a draft preview.
    pub conversation_id: Option<&'a str>,
    pub project_id: &'a str,
    pub settings: &'a LeadSettingsOverrides,
    /// The extension resolution of the conversation.
    pub extensions: &'a Value,
}

pub struct TurnToolSet {
    /// `quick_script` with its final description, and the extension tools that are offered
    /// (on, requirements met), in registry order.
    pub definitions: Vec<ToolSpec>,
    /// Names of extension tools known to the project's registry but not offered now.
    pub unavailable: Vec<String>,
}

#[async_trait]
pub trait TurnTools: Send + Sync {
    async fn tools(&self, input: TurnToolsInput<'_>) -> PortResult<TurnToolSet>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutorResourcesInput<'a> {
    pub cwd: &'a str,
    /// Set when `python_exec` needs a runtime.
    pub python: bool,
    pub python_path: Option<&'a str>,
    pub shell_path: Option<&'a str>,
}

/// The runtimes a capture pins, opaque to this crate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RuntimeResources {
    pub python: Option<Value>,
    pub shell: Value,
}

#[async_trait]
pub trait ExecutorResources: Send + Sync {
    async fn resolve(&self, input: ExecutorResourcesInput<'_>) -> PortResult<RuntimeResources>;
}

// Permission policy (`nerve-tools`) and script scanning (`nerve-extensions`).

#[derive(Debug, Clone, PartialEq)]
pub struct ScriptCall {
    pub operation: String,
    /// `read`, `write` and so on, as the scanner reports it.
    pub risk: Value,
    pub targets: Option<Vec<String>>,
    pub extension_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScriptScan {
    pub risk: ToolRisk,
    /// A complete scan lets operation rules decide the script.
    pub admissible: bool,
    /// The operations named in reasons.
    pub operations: Vec<String>,
    pub calls: Vec<ScriptCall>,
}

#[async_trait]
pub trait ScriptScanner: Send + Sync {
    /// Also reports the owning extension of each call's namespace.
    async fn scan(&self, args: &Value, project_dir: &Path) -> PortResult<ScriptScan>;
    /// The extension that contributes the namespace of a `quick_script` operation.
    async fn extension_of(&self, namespace: &str, project_dir: &Path) -> Option<String>;
}

#[derive(Debug, Clone)]
pub struct PolicyRoots {
    pub project: PathBuf,
    pub nerve_home: PathBuf,
    pub nerve_data: PathBuf,
    pub plans: PathBuf,
}

pub struct PolicyCall<'a> {
    pub tool_name: &'a str,
    pub args: &'a Value,
    /// A `quick_script` operation: `args` is `{operation, targets, risk}`.
    pub nested_operation: bool,
    pub roots: &'a PolicyRoots,
    pub cwd: &'a str,
    pub project_id: &'a str,
    pub conversation_id: &'a str,
    pub project_dir: &'a Path,
    /// Present for a direct `quick_script` call.
    pub script: Option<&'a ScriptScan>,
}

pub struct PolicyLayers<'a> {
    pub selected: &'a PermissionRuleSet,
    pub user: Option<&'a PermissionOverlay>,
    pub project: Option<&'a PermissionOverlay>,
    pub conversation: Option<&'a PermissionOverlay>,
}

pub trait ComposedPolicy: Send + Sync {
    fn snapshot_hash(&self) -> &str;
    /// Normalizes the call and decides it: `decision` (`prompt` becomes `approval`),
    /// `effectiveRisk`, `reason` (with the script's operations when it is not allowed),
    /// `operations`, `matchedRule` and `suggestedRules`. `authority` is filled in by the
    /// caller. May block.
    fn decide(&self, call: PolicyCall<'_>) -> PortResult<Supervision>;
}

pub trait PolicyEngine: Send + Sync {
    fn built_in_rule_sets(&self) -> Vec<PermissionRuleSet>;
    fn compose(&self, layers: PolicyLayers<'_>) -> PortResult<Arc<dyn ComposedPolicy>>;
    /// Derives the call's targets and nothing else: a call that cannot be derived fails as
    /// itself, also while the policy cannot be used. May block.
    fn check(&self, _call: PolicyCall<'_>) -> PortResult<()> {
        Ok(())
    }
}

/// A rule to persist, as "always allow" supplies it.
pub type NewRule = PermissionRule;

// Extensions and MCP (`nerve-extensions`).

#[async_trait]
pub trait ExtensionCatalog: Send + Sync {
    /// Settings definitions at a project; without one, of every extension known so far.
    fn definitions(&self, project_dir: Option<&Path>) -> Vec<crate::extensions::Definition>;
    /// Raised by consent, reload and switch changes.
    fn generation(&self) -> u64;
    async fn entries(
        &self,
        project_dir: Option<&Path>,
    ) -> PortResult<Vec<nerve_contracts::ExtensionCatalogEntry>>;
    /// `granted`, `changed` or `not_found`.
    async fn grant_consent(
        &self,
        target: ExtensionRef<'_>,
        content_hash: &str,
    ) -> PortResult<String>;
    async fn reload(&self, id: Option<&str>) -> PortResult<()>;
}

#[derive(Debug, Clone, Copy)]
pub struct ExtensionRef<'a> {
    pub id: &'a str,
    /// Present for a project extension.
    pub project_dir: Option<&'a Path>,
}

#[async_trait]
pub trait McpNames: Send + Sync {
    /// Reads the project's server names again.
    async fn refresh(&self, project: &ProjectRef) -> PortResult<()>;
    fn names(&self, project_id: &str) -> Vec<String>;
    /// Raised when a project's names change.
    fn generation(&self) -> u64;
    /// The review of one server, `None` when there is no such server.
    async fn review(&self, project_id: Option<&str>, name: &str) -> PortResult<Option<McpReview>>;
    /// The grants to store with a decision on the named digest.
    async fn check_decision(
        &self,
        project_id: Option<&str>,
        resource_key: &str,
        content_digest: &str,
    ) -> PortResult<McpGrantSnapshot>;
}

#[derive(Debug, Clone)]
pub struct McpReview {
    pub review: Value,
}

/// Entries of one layer of extension settings.
pub type ExtensionEntries = nerve_contracts::Record<ExtensionEntry>;
