//! The projects, the selected one, and each project's conversation list.
//!
//! Every project's conversations are their own model ([`ConversationList`]),
//! so a change in one project does not wake views that show another.

use std::collections::{HashMap, HashSet};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter};
use nerve_client::contracts::{ConversationSummary, Project};

use crate::activity::ends_with_result;
use crate::model::assign;
use crate::projects::{ProjectItem, ProjectMemory, build_items, project_key};

/// A project's [`ConversationList`] changed. For views that show the
/// conversations of a project that can change, or of several projects.
pub struct ConversationsChanged {
    pub project_id: String,
}

impl EventEmitter<ConversationsChanged> for ProjectIndex {}

pub struct ProjectIndex {
    projects: Vec<Project>,
    selected: Option<String>,
    lists: HashMap<String, Entity<ConversationList>>,
    /// Project visit times and the last selected project.
    memory: ProjectMemory,
    /// The user's home directory, for `~` paths.
    home: Option<String>,
    /// The server has listed the projects.
    loaded: bool,
}

impl ProjectIndex {
    pub fn new(cx: &App) -> Self {
        Self {
            projects: Vec::new(),
            selected: None,
            lists: HashMap::new(),
            memory: ProjectMemory::load(cx),
            // `USERPROFILE` on Windows, which does not set `HOME`.
            home: std::env::home_dir().and_then(|home| home.into_os_string().into_string().ok()),
            loaded: false,
        }
    }

    pub fn projects(&self) -> &[Project] {
        &self.projects
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// The project at `directory`.
    pub fn at_directory(&self, directory: &str) -> Option<&Project> {
        let key = project_key(directory);
        self.projects
            .iter()
            .find(|p| project_key(&p.directory) == key)
    }

    /// Whether the server's projects have arrived.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn home(&self) -> Option<&str> {
        self.home.as_deref()
    }

    /// The home directory on the server, which may be another machine or run
    /// as another user. Until it is known, this machine's is used.
    pub fn set_home(&mut self, home: &str, cx: &mut Context<Self>) {
        if assign(&mut self.home, Some(home.to_string())) {
            cx.notify();
        }
    }

    /// The project's conversation list, once it is known.
    pub fn list(&self, project_id: &str) -> Option<&Entity<ConversationList>> {
        self.lists.get(project_id)
    }

    pub fn conversations<'a>(&self, project_id: &str, cx: &'a App) -> &'a [ConversationSummary] {
        self.lists
            .get(project_id)
            .map_or(&[], |list| list.read(cx).items())
    }

    /// Every project's top-level conversations.
    pub fn all_conversations<'a>(
        &self,
        cx: &'a App,
    ) -> impl Iterator<Item = &'a ConversationSummary> {
        self.lists.values().flat_map(|list| list.read(cx).items())
    }

    pub fn summary<'a>(
        &self,
        conversation_id: &str,
        cx: &'a App,
    ) -> Option<&'a ConversationSummary> {
        self.all_conversations(cx).find(|c| c.id == conversation_id)
    }

    /// The project whose list holds the conversation.
    pub fn project_of(&self, conversation_id: &str, cx: &App) -> Option<String> {
        self.lists
            .iter()
            .find(|(_, list)| list.read(cx).contains(conversation_id))
            .map(|(project, _)| project.clone())
    }

    /// Every project for the title bar, most recently visited first.
    pub fn items(&self, cx: &App) -> Vec<ProjectItem> {
        build_items(
            &self.projects,
            |project| self.conversations(project, cx),
            self.home(),
            &self.memory.recency,
        )
    }

    /// The project to select when none is: the last selected project, else
    /// the most recently visited, else the first.
    fn default_project(&self) -> Option<String> {
        let key = |p: &Project| project_key(&p.directory);
        let remembered = self.memory.selected.as_deref();
        self.projects
            .iter()
            .find(|p| Some(key(p).as_str()) == remembered)
            .or_else(|| {
                self.projects
                    .iter()
                    .filter_map(|p| self.memory.recency.get(&key(p)).map(|t| (t, p)))
                    .max_by_key(|(t, _)| **t)
                    .map(|(_, p)| p)
            })
            .or(self.projects.first())
            .map(|p| p.id.clone())
    }

    /// Replaces the projects. A selection that is gone moves to the default.
    pub fn set_projects(&mut self, projects: Vec<Project>, cx: &mut Context<Self>) {
        let mut changed = assign(&mut self.projects, projects);
        changed |= self.select_existing();
        changed |= !std::mem::replace(&mut self.loaded, true);
        if changed {
            cx.notify();
        }
    }

    /// Adds a project, or replaces the one with its id.
    pub fn insert_project(&mut self, project: Project, cx: &mut Context<Self>) {
        self.projects.retain(|p| p.id != project.id);
        self.projects.push(project);
        cx.notify();
    }

    /// Drops a project and its conversations and returns their ids. A
    /// selection of it moves to the default project.
    pub fn remove_project(&mut self, project_id: &str, cx: &mut Context<Self>) -> Vec<String> {
        let ids = self
            .conversations(project_id, cx)
            .iter()
            .map(|c| c.id.clone())
            .collect();
        self.lists.remove(project_id);
        self.projects.retain(|p| p.id != project_id);
        self.select_existing();
        cx.notify();
        ids
    }

    fn select_existing(&mut self) -> bool {
        if self.selected().is_some_and(|id| self.project(id).is_some()) {
            return false;
        }
        let default = self.default_project();
        assign(&mut self.selected, default)
    }

    /// Selects a project and remembers that the user worked in it now.
    pub fn select(&mut self, project_id: &str, cx: &mut Context<Self>) {
        if let Some(directory) = self.project(project_id).map(|p| p.directory.clone()) {
            self.memory.visit(&directory, cx);
        }
        self.selected = Some(project_id.to_string());
        // Also for the project already selected: the visit reorders the list.
        cx.notify();
    }

    /// The project's list, created when missing.
    pub fn list_or_insert(
        &mut self,
        project_id: &str,
        cx: &mut Context<Self>,
    ) -> Entity<ConversationList> {
        if let Some(list) = self.lists.get(project_id) {
            return list.clone();
        }
        let list = cx.new(|_| ConversationList::default());
        self.lists.insert(project_id.to_string(), list.clone());
        let project_id = project_id.to_string();
        cx.observe(&list, move |_, _, cx| {
            cx.emit(ConversationsChanged {
                project_id: project_id.clone(),
            })
        })
        .detach();
        cx.notify();
        list
    }
}

/// One project's top-level conversations, in display order.
#[derive(Default)]
pub struct ConversationList {
    items: Vec<ConversationSummary>,
    /// Conversations whose finished, failed or interrupted result the user
    /// has not opened yet. Session-only.
    unseen: HashSet<String>,
}

impl ConversationList {
    pub fn items(&self) -> &[ConversationSummary] {
        &self.items
    }

    pub fn contains(&self, conversation_id: &str) -> bool {
        self.items.iter().any(|c| c.id == conversation_id)
    }

    pub fn unseen(&self) -> &HashSet<String> {
        &self.unseen
    }

    pub fn set(&mut self, mut items: Vec<ConversationSummary>, cx: &mut Context<Self>) {
        items.retain(|c| c.parent_conversation_id.is_none());
        sort_conversations(&mut items);
        if assign(&mut self.items, items) {
            cx.notify();
        }
    }

    /// Adds or updates a conversation. A result that arrives while the user
    /// is not `viewing` it stays marked until they open it (the web app's
    /// `unseen-results`).
    pub fn upsert(&mut self, summary: ConversationSummary, viewing: bool, cx: &mut Context<Self>) {
        let previous = self.items.iter().position(|c| c.id == summary.id);
        if let Some(ix) = previous {
            let previous = &self.items[ix];
            if *previous == summary {
                return;
            }
            if !viewing && ends_with_result(previous, &summary) {
                self.unseen.insert(summary.id.clone());
            }
            self.items[ix] = summary;
        } else {
            self.items.push(summary);
        }
        sort_conversations(&mut self.items);
        cx.notify();
    }

    pub fn remove(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        let before = self.items.len();
        self.items.retain(|c| c.id != conversation_id);
        if self.unseen.remove(conversation_id) || self.items.len() != before {
            cx.notify();
        }
    }

    pub fn mark_seen(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        if self.unseen.remove(conversation_id) {
            cx.notify();
        }
    }
}

/// Pinned first (newest pin first), then most recently updated.
fn sort_conversations(list: &mut [ConversationSummary]) {
    list.sort_by(|a, b| {
        b.pinned_at
            .is_some()
            .cmp(&a.pinned_at.is_some())
            .then_with(|| b.pinned_at.cmp(&a.pinned_at))
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(test)]
#[path = "tests/project_index.rs"]
mod tests;
