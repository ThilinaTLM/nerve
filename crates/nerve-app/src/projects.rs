//! The title bar's project list (the web app's `project-switcher.ts`):
//! projects keyed by directory, ordered by when the user last visited them,
//! and the alphabetical quick tabs. Visit times persist in
//! [`LocalStorage`].

use std::collections::HashMap;

use gpui::App;

use nerve_client::contracts::{ConversationSummary, Project};
use serde::{Deserialize, Serialize};

use crate::activity::{Indicator, most_urgent};
use crate::local_storage::LocalStorage;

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

/// `/home/me/a/b` with home `/home/me` becomes `~/a/b`, and Windows paths
/// likewise: `~\a\b`.
pub fn tilde_path(directory: &str, home: Option<&str>) -> String {
    let path = project_key(directory);
    match home.map(project_key) {
        Some(home) if path == home => "~".into(),
        Some(home) => match path.strip_prefix(&home) {
            Some(rest) if rest.starts_with(['/', '\\']) => format!("~{rest}"),
            _ => path,
        },
        None => path,
    }
}

/// About what fits beside a logo or two buttons on a narrow phone.
const MOST: usize = 30;

/// A folder's path for a narrow line: `~/work/…/services/api`.
pub fn short_path(directory: &str, home: Option<&str>) -> String {
    drop_middle(&tilde_path(directory, home), MOST)
}

/// Where a project's folder is, for a place that already shows its name:
/// `/home/me/Projects/api` is in `~/Projects`.
pub fn place_label(directory: &str, home: Option<&str>) -> String {
    let path = tilde_path(directory, home);
    let parent = match path.rfind(['/', '\\']) {
        // The root and a drive keep their separator.
        Some(0) => &path[..1],
        Some(at) if path[..at].ends_with(':') => &path[..=at],
        Some(at) => &path[..at],
        None => &path,
    };
    drop_middle(parent, MOST)
}

/// A path of at most `most` characters, if whole folders between its first and
/// its last make that possible: `~/work/clients/acme/apps` becomes
/// `~/work/…/apps`. The folders at the end say most, so they stay longest.
fn drop_middle(path: &str, most: usize) -> String {
    let separator = if path.contains('/') { "/" } else { "\\" };
    let segments: Vec<&str> = path.split(separator).collect();
    let fits = |text: &String| text.chars().count() <= most;
    let whole = path.to_string();
    if fits(&whole) {
        return whole;
    }
    // `~`, a drive or the empty start of `/srv` is no folder by itself.
    let mut shortest = None;
    for head in [2, 1] {
        for tail in (1..segments.len().saturating_sub(head)).rev() {
            let mut kept = segments[..head].to_vec();
            kept.push("\u{2026}");
            kept.extend(&segments[segments.len() - tail..]);
            let text = kept.join(separator);
            if fits(&text) {
                return text;
            }
            shortest = Some(text);
        }
    }
    shortest.unwrap_or(whole)
}

/// `~/Projects/work/api` becomes `~/P/w/api`: every segment but the last
/// shortened to its first letter.
pub fn short_label(directory: &str, home: Option<&str>) -> String {
    let path = tilde_path(directory, home);
    // A path of a Windows server has backslashes only.
    let separator = if path.contains('/') { '/' } else { '\\' };
    let segments: Vec<&str> = path.split(separator).collect();
    let last = segments.len() - 1;
    segments
        .iter()
        .enumerate()
        .map(|(ix, s)| {
            // `C:` names the drive.
            if ix == last || s.is_empty() || *s == "~" || s.ends_with(':') {
                s.to_string()
            } else {
                s.chars().next().map(String::from).unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join(&separator.to_string())
}

/// Every project (merged by directory), most recently visited first; never
/// visited ones by their last activity, then by name.
pub fn build_items<'a>(
    projects: &[Project],
    conversations: impl Fn(&str) -> &'a [ConversationSummary],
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
                .flat_map(|p| conversations(&p.id))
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
    pub fn load(cx: &App) -> Self {
        LocalStorage::get(cx, STORAGE_KEY).unwrap_or_default()
    }

    /// Records a visit to `directory`.
    pub fn visit(&mut self, directory: &str, cx: &mut App) {
        let key = project_key(directory);
        self.recency
            .insert(key.clone(), chrono::Utc::now().timestamp_millis());
        self.selected = Some(key);
        LocalStorage::set(cx, STORAGE_KEY, self);
    }
}

/// The project memory's key in [`LocalStorage`].
const STORAGE_KEY: &str = "projects";

#[cfg(test)]
#[path = "tests/projects.rs"]
mod tests;
