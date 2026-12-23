//! What the dialog lists, made from the server's answers and the projects
//! this client knows.

use std::collections::{BTreeMap, HashMap, HashSet};

use gpui::SharedString;
use nerve_client::contracts::{
    FilesystemDirectoriesListResult, FilesystemLocationsGetResult, Project,
};
use nerve_ui::prelude::*;

use super::path::{child_towards, parent};
use crate::projects::{folder_name, project_key, tilde_path};

/// How many folders that hold projects are offered.
const PROJECT_FOLDERS: usize = 5;

/// A folder in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderRow {
    pub name: SharedString,
    pub path: String,
    pub hidden: bool,
    pub git: bool,
    /// The id of the project this folder is.
    pub project: Option<String>,
    /// What tells it from others: its languages, or how many projects are in
    /// it.
    pub detail: SharedString,
}

pub fn folder_rows(
    listing: &FilesystemDirectoriesListResult,
    projects: &[Project],
) -> Vec<FolderRow> {
    let mut is_project: HashMap<&str, &str> = HashMap::new();
    let mut inside: HashMap<&str, usize> = HashMap::new();
    let mut seen = HashSet::new();
    for project in projects {
        let directory = project.directory.trim_end_matches(['/', '\\']);
        let Some((name, itself)) = child_towards(directory, &listing.path) else {
            continue;
        };
        if itself {
            is_project.insert(name, &project.id);
        } else if seen.insert(directory) {
            *inside.entry(name).or_default() += 1;
        }
    }
    listing
        .entries
        .iter()
        .map(|entry| {
            let signals: Vec<String> = entry.signals.iter().map(ToString::to_string).collect();
            let languages = signals.iter().filter_map(|signal| language(signal));
            let detail = match inside.get(entry.name.as_str()) {
                Some(1) => "1 project".to_string(),
                Some(n) => format!("{n} projects"),
                None => languages.collect::<Vec<_>>().join(", "),
            };
            FolderRow {
                name: entry.name.clone().into(),
                path: entry.path.clone(),
                hidden: entry.hidden,
                git: signals.iter().any(|signal| signal == "git"),
                project: is_project.get(entry.name.as_str()).map(|id| id.to_string()),
                detail: detail.into(),
            }
        })
        .collect()
}

fn language(signal: &str) -> Option<&'static str> {
    Some(match signal {
        "package" => "Node",
        "python" => "Python",
        "rust" => "Rust",
        "go" => "Go",
        _ => return None,
    })
}

/// The rows whose name contains `query`, those that start with it first.
pub fn matching(rows: &[FolderRow], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<(bool, usize)> = rows
        .iter()
        .enumerate()
        .filter_map(|(ix, row)| {
            let at = row.name.to_lowercase().find(&query)?;
            Some((at > 0, ix))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, ix)| ix).collect()
}

/// A folder to start from.
#[derive(Clone, Debug)]
pub struct Place {
    pub label: SharedString,
    pub path: String,
    pub icon: IconName,
    /// It is offered because projects are in it.
    pub projects: bool,
}

/// The usual folders, then those that hold projects, most of them first.
/// Drives come last.
pub fn places(found: Option<&FilesystemLocationsGetResult>, projects: &[Project]) -> Vec<Place> {
    let mut all: Vec<Place> = Vec::new();
    for place in found.iter().flat_map(|found| &found.places) {
        all.push(Place {
            label: place.label.clone().into(),
            path: place.path.clone(),
            icon: match place.id.to_string().as_str() {
                "home" => IconName::House,
                "desktop" => IconName::Monitor,
                "documents" => IconName::FileText,
                "downloads" => IconName::Download,
                _ => IconName::FolderTree,
            },
            projects: false,
        });
    }
    let directories: HashSet<String> = projects
        .iter()
        .map(|project| project_key(&project.directory))
        .collect();
    let mut holding: BTreeMap<String, usize> = BTreeMap::new();
    for folder in directories.iter().filter_map(|directory| parent(directory)) {
        *holding.entry(folder).or_default() += 1;
    }
    holding.retain(|folder, _| !all.iter().any(|place| place.path == *folder));
    let mut holding: Vec<(String, usize)> = holding.into_iter().collect();
    holding.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    holding.truncate(PROJECT_FOLDERS);
    let home = found.map(|found| found.home.as_str());
    for (folder, _) in &holding {
        let name = folder_name(folder);
        let same = |other: &str| folder_name(other) == name;
        let twice = holding.iter().filter(|(other, _)| same(other)).count() > 1
            || all.iter().any(|place| place.label == name);
        all.push(Place {
            label: if twice {
                tilde_path(folder, home).into()
            } else {
                name.to_string().into()
            },
            path: folder.clone(),
            icon: IconName::FolderTree,
            projects: true,
        });
    }
    for location in found.iter().flat_map(|found| &found.locations) {
        if all.iter().any(|place| place.path == location.path) {
            continue;
        }
        all.push(Place {
            label: location.label.clone().into(),
            path: location.path.clone(),
            icon: match location.kind.to_string().as_str() {
                "network" => IconName::Server,
                _ => IconName::HardDrive,
            },
            projects: false,
        });
    }
    all
}

#[cfg(test)]
#[path = "tests/rows.rs"]
mod tests;
