//! The title bar's project list (the web app's `project-switcher.ts`):
//! projects keyed by directory, ordered by when the user last visited them,
//! and the alphabetical quick tabs. Visit times persist in
//! `~/.config/nerve-gpui/projects.json`.

use std::collections::HashMap;
use std::path::PathBuf;

use nerve_client::contracts::{ConversationSummary, Project};
use serde::{Deserialize, Serialize};

use crate::activity::{Indicator, most_urgent};

#[derive(Clone, Debug)]
pub struct ProjectItem {
    /// The directory without trailing separators.
    pub key: String,
    pub project: Project,
    /// The folder name, or a short path when two projects share a folder name.
    pub label: String,
    /// The most urgent activity of the project's conversations.
    pub indicator: Indicator,
}

/// A project's identity across daemons: its directory.
pub fn project_key(directory: &str) -> String {
    let trimmed = directory.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        directory.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn folder_name(directory: &str) -> &str {
    let key = directory.trim_end_matches(['/', '\\']);
    key.rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or(key)
}

/// `/home/me/a/b` with home `/home/me` becomes `~/a/b`.
pub fn tilde_path(directory: &str, home: Option<&str>) -> String {
    let path = project_key(directory);
    match home.map(project_key) {
        Some(home) if path == home => "~".into(),
        Some(home) if path.starts_with(&format!("{home}/")) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path,
    }
}

/// `~/Projects/work/api` becomes `~/P/w/api`: every segment but the last
/// shortened to its first letter.
pub fn short_label(directory: &str, home: Option<&str>) -> String {
    let path = tilde_path(directory, home);
    let segments: Vec<&str> = path.split('/').collect();
    let last = segments.len() - 1;
    segments
        .iter()
        .enumerate()
        .map(|(ix, s)| {
            if ix == last || s.is_empty() || *s == "~" {
                s.to_string()
            } else {
                s.chars().next().map(String::from).unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Every project (merged by directory), most recently visited first; never
/// visited ones by their last activity, then by name.
pub fn build_items(
    projects: &[Project],
    conversations: &HashMap<String, Vec<ConversationSummary>>,
    home: Option<&str>,
    recency: &HashMap<String, i64>,
) -> Vec<ProjectItem> {
    let mut by_key: Vec<(String, Vec<&Project>)> = Vec::new();
    for project in projects {
        let key = project_key(&project.directory);
        match by_key.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(project),
            None => by_key.push((key, vec![project])),
        }
    }
    let mut folder_counts: HashMap<&str, usize> = HashMap::new();
    for (_, list) in &by_key {
        *folder_counts
            .entry(folder_name(&list[0].directory))
            .or_default() += 1;
    }
    let mut items: Vec<(ProjectItem, String)> = by_key
        .iter()
        .map(|(key, list)| {
            let project = *list
                .iter()
                .max_by(|a, b| a.updated_at.cmp(&b.updated_at))
                .expect("non-empty");
            let roots: Vec<&ConversationSummary> = list
                .iter()
                .flat_map(|p| conversations.get(&p.id).into_iter().flatten())
                .filter(|c| c.parent_conversation_id.is_none())
                .collect();
            let latest = roots
                .iter()
                .map(|c| {
                    c.last_user_message_at
                        .clone()
                        .unwrap_or_else(|| c.created_at.clone())
                })
                .max();
            let sort_at = match latest {
                Some(latest) if latest > project.updated_at => latest,
                _ => project.updated_at.clone(),
            };
            let folder = folder_name(&project.directory);
            let label = if folder_counts.get(folder).copied().unwrap_or(0) > 1 {
                short_label(&project.directory, home)
            } else {
                folder.to_string()
            };
            let item = ProjectItem {
                key: key.clone(),
                project: project.clone(),
                label,
                indicator: most_urgent(roots.iter().copied()),
            };
            (item, sort_at)
        })
        .collect();
    items.sort_by(|(a, a_at), (b, b_at)| {
        let visited = |k: &str| recency.get(k).copied().unwrap_or(0);
        visited(&b.key)
            .cmp(&visited(&a.key))
            .then_with(|| b_at.cmp(a_at))
            .then_with(|| a.label.cmp(&b.label))
    });
    items.into_iter().map(|(item, _)| item).collect()
}

/// The title bar's tabs: the `limit` most recent projects with the active one
/// in place of the last, plus any project that needs the user. Alphabetical,
/// so a tab keeps its place while recency shifts underneath it.
pub fn quick_items(
    items: &[ProjectItem],
    active_key: Option<&str>,
    limit: usize,
) -> Vec<ProjectItem> {
    if limit == 0 {
        return Vec::new();
    }
    let mut quick: Vec<ProjectItem> = items.iter().take(limit).cloned().collect();
    if let Some(active) = items.iter().find(|i| Some(i.key.as_str()) == active_key)
        && !quick.iter().any(|i| i.key == active.key)
    {
        quick.pop();
        quick.push(active.clone());
    }
    let promoted: Vec<ProjectItem> = items
        .iter()
        .filter(|i| i.indicator.needs_attention() && !quick.iter().any(|q| q.key == i.key))
        .cloned()
        .collect();
    quick.extend(promoted);
    quick.sort_by_key(|i| i.label.to_lowercase());
    quick
}

/// Persisted project state: visit times by project key, and the last
/// selected project.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMemory {
    /// Milliseconds since the epoch, by project key.
    #[serde(default)]
    pub recency: HashMap<String, i64>,
    #[serde(default)]
    pub selected: Option<String>,
}

impl ProjectMemory {
    pub fn load() -> Self {
        memory_path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = memory_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(self)
            && let Err(e) = std::fs::write(&path, bytes)
        {
            log::warn!("could not save {}: {e}", path.display());
        }
    }

    /// Records a visit to `directory`.
    pub fn visit(&mut self, directory: &str) {
        let key = project_key(directory);
        self.recency
            .insert(key.clone(), chrono::Utc::now().timestamp_millis());
        self.selected = Some(key);
        self.save();
    }
}

fn memory_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("nerve-gpui").join("projects.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(id: &str, dir: &str, updated: &str) -> Project {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": folder_name(dir), "directory": dir,
            "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": updated,
        }))
        .unwrap()
    }

    fn conversation(project: &str, status: &str, prompt: &str) -> ConversationSummary {
        serde_json::from_value(serde_json::json!({
            "id": format!("conv_{project}_{status}"), "projectId": project, "title": "T",
            "status": status, "createdAt": "2026-01-01T00:00:00.000Z",
            "updatedAt": prompt, "lastUserMessageAt": prompt, "childCount": 0,
            "paused": false, "pendingWork": false, "references": [], "pendingInput": null,
            "completedAt": null, "pinnedAt": null, "statusClearedAt": null,
            "parentConversationId": null, "parentToolCallId": null,
        }))
        .unwrap()
    }

    fn labels(items: &[ProjectItem]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    #[test]
    fn labels_shorten_paths_and_disambiguate_folders() {
        let home = Some("/home/me");
        assert_eq!(tilde_path("/home/me/Projects/api/", home), "~/Projects/api");
        assert_eq!(short_label("/home/me/Projects/api", home), "~/P/api");
        let projects = [
            project("a", "/home/me/work/api", "2026-01-01T00:00:00.000Z"),
            project("b", "/home/me/play/api", "2026-01-01T00:00:00.000Z"),
            project("c", "/home/me/web", "2026-01-01T00:00:00.000Z"),
        ];
        let items = build_items(&projects, &HashMap::new(), home, &HashMap::new());
        let mut l = labels(&items);
        l.sort();
        assert_eq!(l, ["web", "~/p/api", "~/w/api"]);
    }

    #[test]
    fn orders_by_visit_then_activity_and_quick_tabs_are_alphabetical() {
        let projects = [
            project("a", "/p/alpha", "2026-01-01T00:00:00.000Z"),
            project("b", "/p/beta", "2026-01-02T00:00:00.000Z"),
            project("c", "/p/gamma", "2026-01-03T00:00:00.000Z"),
            project("d", "/p/delta", "2026-01-01T00:00:00.000Z"),
        ];
        let mut conversations = HashMap::new();
        conversations.insert(
            "a".to_string(),
            vec![conversation("a", "idle", "2026-02-01T00:00:00.000Z")],
        );
        conversations.insert(
            "d".to_string(),
            vec![conversation("d", "failed", "2025-01-01T00:00:00.000Z")],
        );
        let recency = HashMap::from([("/p/beta".to_string(), 5)]);
        let items = build_items(&projects, &conversations, None, &recency);
        // Visited first, then by latest prompt or update.
        assert_eq!(labels(&items), ["beta", "alpha", "gamma", "delta"]);

        // Two recent, the active one replaces the last, the failed one is promoted.
        let quick = quick_items(&items, Some("/p/gamma"), 2);
        assert_eq!(labels(&quick), ["beta", "delta", "gamma"]);
    }
}
