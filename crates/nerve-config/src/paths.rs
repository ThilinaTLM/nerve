//! Where each scope's documents are, and the checks that keep them there.

use std::path::{Path, PathBuf};

use nerve_contracts::{AgentScope, ConversationScope};

use crate::error::{ConfigError, Result};

fn assert_segment(value: &str, label: &str) -> Result<()> {
    if value.is_empty() || value == "." || value == ".." || value.contains(['/', '\\', '\0']) {
        return Err(ConfigError::msg(format!("Invalid {label}.")));
    }
    Ok(())
}

fn is_conversation_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The fixed locations of one home.
#[derive(Debug, Clone)]
pub struct ConfigPaths {
    pub home: PathBuf,
    /// The operating system user's home, where `.agents/skills` is.
    pub user_home: PathBuf,
}

/// `<project>/.nerve/config`.
pub fn project_config_dir(project_directory: &Path) -> PathBuf {
    project_directory.join(".nerve").join("config")
}

impl ConfigPaths {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self {
            home: home.into(),
            user_home: nerve_storage::paths::user_home(),
        }
    }

    pub fn user_config_dir(&self) -> PathBuf {
        self.home.join("config")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.home.join("data")
    }

    pub fn conversation_config_dir(&self, id: &str) -> Result<PathBuf> {
        assert_segment(id, "conversation id")?;
        if !is_conversation_id(id) {
            return Err(ConfigError::msg("Invalid conversation id."));
        }
        Ok(self
            .home
            .join("data")
            .join("conversations")
            .join(id)
            .join("config"))
    }

    /// `<home>/agent/agent-profiles` or `<project>/.nerve/agent-profiles`.
    pub fn profile_dir(&self, project_directory: Option<&Path>) -> PathBuf {
        match project_directory {
            Some(directory) => directory.join(".nerve").join("agent-profiles"),
            None => self.home.join("agent").join("agent-profiles"),
        }
    }

    pub fn summaries(&self) -> PathBuf {
        self.home
            .join("cache")
            .join("conversation-agent-summaries.json")
    }

    /// The directory holding `agent.json`, `extensions.json` and `permissions.json` of a
    /// scope. `project` resolves a project id to its directory.
    pub fn scope_dir(
        &self,
        scope: &AgentScope,
        project: impl Fn(&str) -> Option<String>,
    ) -> Result<PathBuf> {
        match scope {
            AgentScope::User => Ok(self.user_config_dir()),
            AgentScope::Project { project_id, .. } => {
                assert_segment(project_id, "project id")?;
                let directory = project(project_id)
                    .ok_or_else(|| ConfigError::msg(format!("Project not found: {project_id}")))?;
                Ok(project_config_dir(Path::new(&directory)))
            }
            AgentScope::Conversation {
                conversation_id, ..
            } => self.conversation_config_dir(conversation_id),
        }
    }
}

pub fn scope_name(scope: &AgentScope) -> ConversationScope {
    match scope {
        AgentScope::User => ConversationScope::User,
        AgentScope::Project { .. } => ConversationScope::Project,
        AgentScope::Conversation { .. } => ConversationScope::Conversation,
    }
}

#[cfg(test)]
#[path = "tests/paths.rs"]
mod tests;
