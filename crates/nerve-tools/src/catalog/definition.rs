use nerve_compat::number::to_js_string;
use nerve_contracts::{
    DurablePermission, ExtensionToolView, PermissionRuleKind, PermissionTargetKind, StaticToolRisk,
    ToolDescriptor, ToolDescriptorPermission, ToolExecutionKind, ToolGroupName, ToolKind, ToolRisk,
    ToolTrait,
};
use serde::Deserialize;
use serde_json::value::RawValue;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDefinition {
    pub name: String,
    /// Whether the tool belongs to the core list (not orchestration).
    #[serde(default = "yes")]
    pub core: bool,
    pub label: String,
    pub description: String,
    pub group: ToolGroupName,
    pub base_risk: ToolRisk,
    pub traits: Vec<ToolTrait>,
    pub execution_kind: ToolExecutionKind,
    #[serde(default)]
    pub execution_mode: Option<ExecutionMode>,
    #[serde(default)]
    pub permission: Option<ToolPermission>,
    pub permission_metadata: PermissionMetadata,
    /// The JSON Schema of the arguments, byte for byte as models receive it.
    pub parameters: Box<RawValue>,
    #[serde(default)]
    pub extension: Option<ToolExtension>,
    /// The semantic result projection policy; never exposed to clients.
    #[serde(default)]
    pub agent_result: serde_json::Value,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    Sequential,
    Parallel,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPermission {
    pub durable_allow: DurablePermission,
    #[serde(default)]
    pub targets: Vec<PermissionTarget>,
}

/// Where a call's permission targets come from.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PermissionTarget {
    Path {
        access: TargetAccess,
        scope: TargetScope,
        arguments: Vec<String>,
        #[serde(default, rename = "defaultValue")]
        default_value: Option<String>,
    },
    WebHost {
        argument: String,
    },
    CommandSegments {
        argument: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetAccess {
    Read,
    Write,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetScope {
    Exact,
    Tree,
}

/// What permission rules can filter a tool on.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionMetadata {
    pub kind: ToolKind,
    pub groups: Vec<String>,
    pub base_risk: StaticToolRisk,
    pub primary_arguments: Vec<String>,
    pub target_kinds: Vec<PermissionTargetKind>,
    pub primary_target_complete: bool,
}

/// The extension that contributes a tool.
#[derive(Debug, Clone, Deserialize)]
pub struct ToolExtension {
    pub id: String,
    pub name: String,
    pub view: ExtensionToolView,
}

impl ToolDefinition {
    pub fn descriptor(&self) -> ToolDescriptor {
        let metadata = &self.permission_metadata;
        let permission = self.permission.as_ref();
        let rule_kind = match permission.and_then(|p| p.targets.first()) {
            Some(PermissionTarget::Path { .. }) => PermissionRuleKind::PathGlob,
            Some(PermissionTarget::CommandSegments { .. }) => PermissionRuleKind::CommandGlob,
            Some(PermissionTarget::WebHost { .. }) => PermissionRuleKind::UrlGlob,
            None => PermissionRuleKind::Tool,
        };
        ToolDescriptor {
            name: self.name.clone().into(),
            kind: metadata.kind,
            groups: metadata.groups.clone(),
            base_risk: metadata.base_risk,
            primary_arguments: metadata.primary_arguments.clone(),
            target_kinds: metadata.target_kinds.clone(),
            // These classify a call from its arguments.
            argument_sensitive: matches!(
                self.name.as_str(),
                "bash" | "async_bash" | "quick_script"
            ),
            description: self.description.clone(),
            group: self.group,
            extension: self.extension.as_ref().map(|e| e.id.clone()),
            view: self.extension.as_ref().map(|e| e.view.clone()),
            execution_kind: self.execution_kind,
            traits: self.traits.clone(),
            permission: ToolDescriptorPermission {
                durable_allow: permission.map_or(DurablePermission::Tool, |p| p.durable_allow),
                rule_kind,
            },
        }
    }

    /// The `bash` definition for the current settings; other tools come back unchanged.
    pub fn with_bash_settings(
        &self,
        auto_promotion: bool,
        promote_after_ms: u64,
        max_timeout_ms: u64,
    ) -> serde_json::Result<Self> {
        let mut built = self.clone();
        if self.name != "bash" {
            return Ok(built);
        }
        let max_seconds = max_timeout_ms / 1000;
        let background = if auto_promotion {
            let after = to_js_string(promote_after_ms as f64 / 1000.0);
            format!("Moves to the background after {after}s (`background: true` returns at once)")
        } else {
            format!(
                "Requires timeout (max {max_seconds}s); the process is killed when it expires. `background: true` returns at once"
            )
        };
        built.description = format!(
            "Run a shell command in the project. Use read, grep, find and ls instead of cat/sed/head/tail/rg, and quick_script `launches.*` for the user's dev servers. {background}; background runs notify you on exit."
        );
        if !auto_promotion {
            let mut schema: serde_json::Value = serde_json::from_str(self.parameters.get())?;
            schema["properties"]["timeout"] = serde_json::json!(
                { "type": "integer", "minimum": 1, "maximum": max_seconds }
            );
            if let Some(required) = schema["required"].as_array_mut() {
                required.push("timeout".into());
            }
            built.parameters = RawValue::from_string(nerve_compat::json::stringify(&schema)?)?;
        }
        Ok(built)
    }
}
