//! The launch domain as the panel reads it: runs (`launch.list`), saved
//! definitions and folders (`launchDefinition.list`) and configuration
//! issues. Read loosely, field by field, like the status bar always has:
//! one odd record must not hide the rest, and a newer daemon may add fields.

use serde::{Deserialize, Serialize};

/// The run states of `launchStatusSchema`; a state this client does not know
/// reads as [`LaunchStatus::Unknown`] (not active, not removable).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchStatus {
    Starting,
    Running,
    Ready,
    Stopping,
    Completed,
    Failed,
    TimedOut,
    Cancelled,
    #[serde(other)]
    Unknown,
}

impl LaunchStatus {
    /// The process is still alive (it occupies a run slot).
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Running | Self::Ready | Self::Stopping
        )
    }

    /// A finished run that can be deleted.
    pub fn is_removable(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::TimedOut | Self::Cancelled
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Starting => "Starting",
            Self::Running => "Running",
            Self::Ready => "Ready",
            Self::Stopping => "Stopping",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::TimedOut => "Timed out",
            Self::Cancelled => "Cancelled",
            Self::Unknown => "Unknown",
        }
    }
}

/// One run of a command (`launchRecordSchema`, the parts the panel uses).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRecord {
    pub id: String,
    #[serde(default)]
    pub definition_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    pub cwd: String,
    pub command: String,
    pub status: LaunchStatus,
    /// ISO 8601; sorts as text.
    pub started_at: String,
    #[serde(default)]
    pub finished_at: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub exit_code: Option<i64>,
    #[serde(default)]
    pub signal: Option<String>,
    #[serde(default)]
    pub restart_root_launch_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunPolicy {
    #[default]
    Single,
    Concurrent,
}

impl RunPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Concurrent => "concurrent",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchDefinition {
    pub id: String,
    pub scope: Scope,
    #[serde(default)]
    pub parent_folder_id: Option<String>,
    pub order: i64,
    #[serde(default)]
    pub label: Option<String>,
    pub command: String,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub port: Option<u32>,
    #[serde(default)]
    pub run_policy: RunPolicy,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub project_id: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchFolder {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub parent_folder_id: Option<String>,
    pub order: i64,
}

/// A project's saved launches. `revision` is opaque: it only says which
/// snapshot an edit was made against.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub revision: String,
    #[serde(default)]
    pub folders: Vec<LaunchFolder>,
    #[serde(default)]
    pub definitions: Vec<LaunchDefinition>,
}

/// A process holding a saved launch's port (`launchPortConflictListenerSchema`).
/// Sent back as is to confirm terminating it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortListener {
    pub protocol: String,
    pub address: String,
    pub port: u32,
    pub pid: u32,
    pub identity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_name: Option<String>,
}

/// A saved launch could not start because its port is taken.
#[derive(Clone, Debug, PartialEq)]
pub struct PortConflict {
    pub definition: LaunchDefinition,
    pub port: u32,
    pub listeners: Vec<PortListener>,
}

/// A problem with a project's configuration file (`project.configuration.health`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigIssue {
    pub project_id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub reset_description: String,
    pub path: String,
    /// `migrated`, `corrupted`, `incompatible` or `legacy`.
    pub classification: String,
    /// The old files of a `legacy` issue.
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub reset_offered: bool,
}

impl ConfigIssue {
    /// The launch definitions file is unusable (not merely migrated).
    pub fn blocks_launches(&self) -> bool {
        self.kind == "launch-definitions" && self.classification != "migrated"
    }

    /// The `project.configuration.resolve` request that reloads the file, or
    /// (the user confirmed) resets it; old files are moved away instead.
    pub fn resolve_params(&self, reset: bool) -> serde_json::Value {
        let legacy = reset && self.classification == "legacy";
        let mut params = serde_json::json!({
            "projectId": self.project_id,
            "type": if legacy { "legacy-files" } else { self.kind.as_str() },
            "action": match (reset, legacy) {
                (false, _) => "reload",
                (true, false) => "reset",
                (true, true) => "remove-legacy",
            },
        });
        if reset {
            params["confirmed"] = true.into();
        }
        params
    }

    /// What the user sees (the web's `issueMessage`).
    pub fn display_message(&self) -> &str {
        if self.classification == "incompatible" {
            "Written by a newer Nerve. Upgrade Nerve to use it; the file is left untouched."
        } else {
            &self.message
        }
    }
}

/// An entry of the catalog tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    Folder,
    Definition,
}

impl EntryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Definition => "definition",
        }
    }
}

/// A folder or a definition (`launchCatalogEntryRefSchema`); also the tree's key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryRef {
    pub kind: EntryKind,
    pub id: String,
}

impl EntryRef {
    pub fn folder(id: impl Into<String>) -> Self {
        Self {
            kind: EntryKind::Folder,
            id: id.into(),
        }
    }

    #[cfg(test)]
    pub fn definition(id: impl Into<String>) -> Self {
        Self {
            kind: EntryKind::Definition,
            id: id.into(),
        }
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({ "kind": self.kind.as_str(), "id": self.id })
    }
}

/// The runs of a `launch.list` result. A record that does not read is
/// skipped, so one odd record cannot hide the rest.
pub fn parse_launches(result: &serde_json::Value) -> Vec<LaunchRecord> {
    result["launches"]
        .as_array()
        .map(|launches| {
            launches
                .iter()
                .filter_map(|launch| match serde_json::from_value(launch.clone()) {
                    Ok(record) => Some(record),
                    Err(e) => {
                        tracing::warn!("launch.list: skipped a record: {e}");
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The catalog of a `launchDefinition.list` result. Definitions and folders
/// that do not read are skipped like runs; a result without a catalog or a
/// revision is an error (editing needs the revision).
pub fn parse_catalog(result: &serde_json::Value) -> Result<Catalog, String> {
    let catalog = &result["catalog"];
    let revision = catalog["revision"]
        .as_str()
        .ok_or("the launch catalog has no revision")?;
    fn items<T: serde::de::DeserializeOwned>(list: &serde_json::Value, what: &str) -> Vec<T> {
        list.as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|item| match serde_json::from_value(item.clone()) {
                        Ok(item) => Some(item),
                        Err(e) => {
                            tracing::warn!("launch catalog: skipped a {what}: {e}");
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    Ok(Catalog {
        revision: revision.to_string(),
        folders: items(&catalog["folders"], "folder"),
        definitions: items(&catalog["definitions"], "definition"),
    })
}

/// A project's issues from a `project.configuration.health` result or notice.
pub fn parse_health(health: &serde_json::Value) -> Option<(String, Vec<ConfigIssue>)> {
    let project = health["projectId"].as_str()?.to_string();
    let issues = health["issues"]
        .as_array()?
        .iter()
        .filter_map(|issue| serde_json::from_value(issue.clone()).ok())
        .collect();
    Some((project, issues))
}

#[cfg(test)]
#[path = "tests/types.rs"]
mod tests;
