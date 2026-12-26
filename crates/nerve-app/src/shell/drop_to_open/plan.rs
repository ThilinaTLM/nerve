//! What a set of dropped paths offers to open (the web's `drop-to-open.ts`).

use std::path::{Path, PathBuf};

/// A dropped path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    pub folder: bool,
}

/// A folder that can be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    /// Set when the folder is already a project.
    pub project: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub title: String,
    pub description: String,
    /// The first is preselected; empty when nothing can be opened.
    pub rows: Vec<Row>,
}

fn base_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// `project` names the project already at a folder, if any.
pub fn plan(items: &[Item], project: impl Fn(&Path) -> Option<(String, String)>) -> Plan {
    let row = |path: &Path| match project(path) {
        Some((id, name)) => Row {
            path: path.to_path_buf(),
            name,
            project: Some(id),
        },
        None => Row {
            path: path.to_path_buf(),
            name: base_name(path),
            project: None,
        },
    };
    let plan = |title: String, description: String, rows| Plan {
        title,
        description,
        rows,
    };
    if let [item] = items {
        if item.folder {
            let row = row(&item.path);
            return if row.project.is_some() {
                plan(
                    format!("Switch to {}?", row.name),
                    "This folder is already one of your projects.".into(),
                    vec![row],
                )
            } else {
                plan(
                    "Open dropped folder?".into(),
                    "It will be added to your projects.".into(),
                    vec![row],
                )
            };
        }
        if let Some(parent) = item.path.parent() {
            return plan(
                "Open the containing folder?".into(),
                format!(
                    "You dropped {}. Nerve opens folders, not files.",
                    base_name(&item.path)
                ),
                vec![row(parent)],
            );
        }
    }
    let rows: Vec<Row> = items
        .iter()
        .filter(|item| item.folder)
        .map(|item| row(&item.path))
        .collect();
    if rows.is_empty() {
        plan(
            "Nothing to open".into(),
            "None of the dropped items are folders.".into(),
            rows,
        )
    } else {
        plan(
            "Open one of the dropped folders".into(),
            "Pick the folder to open as a project.".into(),
            rows,
        )
    }
}

#[cfg(test)]
#[path = "tests/plan.rs"]
mod tests;
