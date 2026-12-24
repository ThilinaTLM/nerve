//! The tools a model can call: the built-in definitions, those other crates register at
//! startup and the direct tools of installed extensions, per project.
//!
//! The built-in definitions are exported from `@nervekit/tools`
//! (`compat/export-catalog.mjs`); only the `bash` definition depends on settings.

mod arguments;
mod definition;

pub use arguments::{argument_errors, normalize_arguments};
pub use definition::{
    ExecutionMode, PermissionMetadata, PermissionTarget, TargetAccess, TargetScope, ToolDefinition,
    ToolExtension, ToolPermission,
};

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use nerve_contracts::{ToolDescriptor, ToolRisk};

use crate::compat_js::PolicyHost;
use crate::policy::shell::{ShellRisk, assess_shell_command};

const BUILTIN: &str = include_str!("../../assets/catalog.json");

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CatalogError {
    #[error("Duplicate tool definition: {0}")]
    Duplicate(String),
    #[error("Unknown tool: {0}")]
    Unknown(String),
}

type Definitions = Vec<Arc<ToolDefinition>>;

pub struct Catalog {
    builtin: Definitions,
    registered: RwLock<Definitions>,
    scoped: RwLock<HashMap<String, Arc<Definitions>>>,
}

/// Project directories are keys: compare them without trailing slashes.
fn scope_key(project_dir: &str) -> &str {
    let trimmed = project_dir.trim_end_matches('/');
    if trimmed.is_empty() {
        &project_dir[..project_dir.len().min(1)]
    } else {
        trimmed
    }
}

fn find<'a>(list: &'a Definitions, name: &str) -> Option<&'a Arc<ToolDefinition>> {
    list.iter().find(|definition| definition.name == name)
}

impl Catalog {
    /// The built-in tools. Fails only if the compiled-in export is broken.
    pub fn new() -> serde_json::Result<Self> {
        let builtin: Vec<ToolDefinition> = serde_json::from_str(BUILTIN)?;
        Ok(Self {
            builtin: builtin.into_iter().map(Arc::new).collect(),
            registered: RwLock::default(),
            scoped: RwLock::default(),
        })
    }

    /// Adds core definitions owned by another crate (`quick_script`). Registering the same
    /// definition again is a no-op.
    pub fn register(&self, definition: ToolDefinition) -> Result<(), CatalogError> {
        let mut registered = self
            .registered
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let existing =
            find(&self.builtin, &definition.name).or_else(|| find(&registered, &definition.name));
        match existing {
            Some(existing) if existing.label == definition.label => Ok(()),
            Some(_) => Err(CatalogError::Duplicate(definition.name)),
            None => {
                registered.push(Arc::new(definition));
                Ok(())
            }
        }
    }

    /// Replaces the direct tools of a project's installed extensions (`""`: no project).
    pub fn set_scoped(&self, project_dir: &str, definitions: Vec<ToolDefinition>) {
        let key = scope_key(project_dir);
        let mut scoped = self.scoped.write().unwrap_or_else(PoisonError::into_inner);
        if definitions.is_empty() {
            scoped.remove(key);
        } else {
            let definitions = definitions.into_iter().map(Arc::new).collect();
            scoped.insert(key.to_owned(), Arc::new(definitions));
        }
    }

    /// The direct extension tools of a project.
    pub fn scoped(&self, project_dir: &str) -> Arc<Definitions> {
        let scoped = self.scoped.read().unwrap_or_else(PoisonError::into_inner);
        scoped
            .get(scope_key(project_dir))
            .cloned()
            .unwrap_or_default()
    }

    /// A tool by name: the project's extension tools first, then core and built-in tools.
    pub fn definition(&self, name: &str, project_dir: Option<&str>) -> Option<Arc<ToolDefinition>> {
        if let Some(project) = project_dir
            && let Some(found) = find(&self.scoped(project), name)
        {
            return Some(found.clone());
        }
        if let Some(found) = find(&self.builtin, name) {
            return Some(found.clone());
        }
        let registered = self
            .registered
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        find(&registered, name).cloned()
    }

    pub fn require(
        &self,
        name: &str,
        project_dir: Option<&str>,
    ) -> Result<Arc<ToolDefinition>, CatalogError> {
        self.definition(name, project_dir)
            .ok_or_else(|| CatalogError::Unknown(name.to_owned()))
    }

    /// Built-in and registered definitions, in the order clients list them.
    pub fn all(&self) -> Definitions {
        let registered = self
            .registered
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        self.builtin
            .iter()
            .chain(registered.iter())
            .cloned()
            .collect()
    }

    /// [`Catalog::all`] without the orchestration tools.
    pub fn core(&self) -> Definitions {
        let mut all = self.all();
        all.retain(|definition| definition.core);
        all
    }

    pub fn descriptors(&self) -> Vec<ToolDescriptor> {
        self.all().iter().map(|d| d.descriptor()).collect()
    }

    /// The risk of a call, which a few tools derive from their arguments. A tool whose
    /// classification runs extension code (`quick_script`) is classified by its owner.
    pub fn classify_risk(
        &self,
        host: &PolicyHost,
        definition: &ToolDefinition,
        args: &serde_json::Value,
    ) -> ToolRisk {
        match definition.name.as_str() {
            "bash" => {
                let command = args["command"].as_str().unwrap_or_default();
                match assess_shell_command(host, command).risk {
                    ShellRisk::Read => ToolRisk::Read,
                    ShellRisk::Command => ToolRisk::Command,
                    ShellRisk::Destructive => ToolRisk::Destructive,
                }
            }
            "async_bash" => match args["action"].as_str() {
                Some("list" | "status" | "logs") => ToolRisk::Read,
                _ => ToolRisk::Command,
            },
            _ => definition.base_risk,
        }
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
