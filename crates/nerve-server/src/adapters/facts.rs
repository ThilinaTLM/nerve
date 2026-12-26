//! What the configuration and permission services read about projects and conversations.
//! Lookups that must answer from memory use a copy refreshed before each admission.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::ports::{
    BuiltinTools, BuiltinToolsInput, ConversationFacts, ConversationRef, PortError, PortResult,
    ProjectLookup, ProjectRef, ToolFacts, ToolSpec,
};
use nerve_storage::db::Db;
use nerve_tools::catalog::Catalog;
use serde_json::Value;

#[derive(Default)]
struct Memory {
    projects: Vec<ProjectRef>,
    directories: HashMap<String, String>,
    generation: u64,
}

pub struct Facts {
    db: Db,
    memory: Mutex<Memory>,
}

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError(error.to_string())
}

impl Facts {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            memory: Mutex::default(),
        }
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn working_directory_of(&self, id: &str) -> Option<String> {
        self.memory().directories.get(id).cloned()
    }

    pub async fn refresh(&self) -> PortResult<()> {
        let (projects, directories) = self
            .db
            .call(|session| {
                let db = session.conn();
                let projects = db
                    .prepare("SELECT id, directory FROM project ORDER BY id")?
                    .query_map([], |row| {
                        Ok(ProjectRef {
                            id: row.get(0)?,
                            directory: row.get(1)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                let directories = db
                    .prepare("SELECT id, working_directory FROM conversation")?
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<Result<HashMap<String, String>, _>>()?;
                Ok::<_, ConfigError>((projects, directories))
            })
            .await
            .map_err(failed)?;
        let mut memory = self.memory();
        if memory.projects != projects {
            memory.generation += 1;
            memory.projects = projects;
        }
        memory.directories = directories;
        Ok(())
    }
}

impl ProjectLookup for Facts {
    fn project(&self, id: &str) -> Option<ProjectRef> {
        self.memory().projects.iter().find(|p| p.id == id).cloned()
    }

    fn projects(&self) -> Vec<ProjectRef> {
        self.memory().projects.clone()
    }

    fn generation(&self) -> u64 {
        self.memory().generation
    }
}

#[async_trait]
impl ConversationFacts for Facts {
    async fn conversation(&self, id: &str) -> PortResult<Option<ConversationRef>> {
        let id = id.to_owned();
        self.db
            .call(move |session| {
                let mut statement = session.conn().prepare(
                    "SELECT project_id, parent_conversation_id FROM conversation WHERE id = ?",
                )?;
                let mut rows = statement.query_map([id], |row| {
                    Ok(ConversationRef {
                        project_id: row.get(0)?,
                        parent_id: row.get(1)?,
                    })
                })?;
                Ok::<_, ConfigError>(rows.next().transpose()?)
            })
            .await
            .map_err(failed)
    }

    fn working_directory(&self, id: &str) -> Option<String> {
        self.memory().directories.get(id).cloned()
    }

    async fn children(&self, id: &str) -> PortResult<Vec<String>> {
        let id = id.to_owned();
        self.db
            .call(move |session| {
                let children = session
                    .conn()
                    .prepare("SELECT id FROM conversation WHERE parent_conversation_id = ?")?
                    .query_map([id], |row| row.get(0))?
                    .collect::<Result<Vec<String>, _>>()?;
                Ok::<_, ConfigError>(children)
            })
            .await
            .map_err(failed)
    }
}

/// An enum of the contracts as its wire word.
fn word(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

const ENGINE_TOOLS: [&str; 6] = [
    "ask_user",
    "plan_present",
    "async_bash",
    "subagent_prompt",
    "subagent_status",
    "subagent_stop",
];

pub struct CatalogTools(pub Arc<Catalog>);

#[async_trait]
impl BuiltinTools for CatalogTools {
    /// The built-in tools; the engine adds its own, which pause or orchestrate.
    async fn definitions(&self, input: BuiltinToolsInput<'_>) -> PortResult<Vec<ToolSpec>> {
        let settings = serde_json::to_value(input.settings).map_err(failed)?;
        let bash = &settings["tools"]["bash"]["settings"];
        let number = |value: &Value, default| value.as_f64().map_or(default, |n| n as u64);
        let auto = bash["autoPromotion"]["enabled"].as_bool().unwrap_or(true);
        let after = number(&bash["autoPromotion"]["afterMs"], 120_000);
        let max = number(&bash["maxTimeoutMs"], 900_000);
        // Core, built-in and registered tools, then those of the project's installed extensions.
        let project = input.project_dir.to_string_lossy();
        self.0
            .all()
            .iter()
            .chain(self.0.scoped(&project).iter())
            .filter(|definition| !ENGINE_TOOLS.contains(&definition.name.as_str()))
            .map(|definition| {
                let definition = definition
                    .with_bash_settings(auto, after, max)
                    .map_err(failed)?;
                Ok(ToolSpec {
                    parameters: serde_json::from_str(definition.parameters.get())
                        .map_err(failed)?,
                    name: definition.name,
                    label: definition.label,
                    extension_id: definition.extension.as_ref().map(|e| e.id.clone()),
                    description: definition.description,
                })
            })
            .collect()
    }

    fn known_tools(&self, project_dir: Option<&Path>) -> Vec<ToolFacts> {
        let scoped = project_dir.map(|dir| self.0.scoped(&dir.to_string_lossy()));
        self.0
            .all()
            .iter()
            .chain(scoped.iter().flat_map(|tools| tools.iter()))
            .map(|definition| {
                let facts = &definition.permission_metadata;
                ToolFacts {
                    name: definition.name.clone(),
                    kind: word(&facts.kind),
                    groups: facts.groups.clone(),
                    base_risk: word(&facts.base_risk),
                    primary_arguments: facts.primary_arguments.clone(),
                    target_kinds: facts.target_kinds.iter().map(word).collect(),
                    extension_id: definition.extension.as_ref().map(|e| e.id.clone()),
                }
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "tests/facts.rs"]
mod tests;
