//! What ties file tabs to diffs at the workspace: the Compare tab of a file's
//! changed-on-disk conflict ([`ComparePane`]) and the Changes item of a file
//! tab's More menu, which opens the file's Git diff tab. File panes only raise
//! [`FileEvent`]s; the tabs are opened here.

use std::collections::HashMap;

use gpui::{AppContext as _, Context, Entity, Task};
use nerve_client::contracts::GitProjectFilesStatusGetParams;
use nerve_client::contracts::operations::GitProjectFilesStatusGet;

use super::Workspace;
use crate::files::changes::diff_tab;
use crate::files::compare::ComparePane;
use crate::files::git_status::FileStatus;
use crate::files::pane::{FileEvent, FilePane};
use crate::git::GitEvent;
use crate::git_diff::GitDiffTab;
use crate::tabs::{CompareTab, FileTab, Tab, TabKey};

#[derive(Default)]
pub(super) struct Links {
    /// The open comparison tabs, by tab id.
    pub compare_panes: HashMap<String, Entity<ComparePane>>,
    /// The Git diff each open file tab's Changes item opens, by file tab id.
    changes: HashMap<String, GitDiffTab>,
    task: Option<Task<()>>,
}

impl Workspace {
    /// Reads file statuses again whenever Git reports a change.
    pub(super) fn watch_links(&mut self, cx: &mut Context<Self>) {
        let git = self.store.read(cx).git.clone();
        cx.subscribe(&git, |this, _, _: &GitEvent, cx| this.refresh_changes(cx))
            .detach();
    }

    /// A file pane was created: route its events.
    pub(super) fn file_pane_added(
        &mut self,
        pane: &Entity<FilePane>,
        file: &FileTab,
        cx: &mut Context<Self>,
    ) {
        let file = file.clone();
        cx.subscribe(pane, move |this, _, event: &FileEvent, cx| match event {
            FileEvent::CompareRequested => {
                let compare = CompareTab::new(&file);
                this.store.update(cx, |s, cx| s.open_compare(compare, cx));
            }
            FileEvent::ChangesRequested => {
                if let Some(diff) = this.links.changes.get(&file.id()).cloned() {
                    this.store.update(cx, |s, cx| s.open_git_diff(diff, cx));
                }
            }
        })
        .detach();
        self.refresh_changes(cx);
    }

    /// Which open files of the selected project have Git changes.
    fn refresh_changes(&mut self, cx: &mut Context<Self>) {
        let (project, workbench, repos, files) = {
            let store = self.store.read(cx);
            let Some(project) = store.selected_project(cx).map(str::to_string) else {
                return;
            };
            let repos: Vec<String> = store
                .git
                .read(cx)
                .snapshot()
                .map(|s| {
                    s.summaries
                        .iter()
                        .filter(|r| r.is_repo)
                        .map(|r| r.relative_path.clone())
                        .collect()
                })
                .unwrap_or_default();
            let files: Vec<FileTab> = store.tabs(cx).files().cloned().collect();
            (project, store.workbench.clone(), repos, files)
        };
        if files.is_empty() {
            return;
        }
        self.links.task = Some(cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<GitProjectFilesStatusGet>(&GitProjectFilesStatusGetParams {
                    project_id: project,
                    refresh: false,
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                // No status (not a repository, or a failed read): no Changes.
                let statuses: Vec<FileStatus> = result
                    .map(|r| {
                        r.files
                            .iter()
                            .map(|f| FileStatus {
                                path: f.path.clone(),
                                index: f.index.chars().next().unwrap_or(' '),
                                worktree: f.worktree.chars().next().unwrap_or(' '),
                                untracked: f.untracked,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                for file in &files {
                    let id = file.id();
                    match diff_tab(&file.path, &repos, &statuses) {
                        Some(diff) => {
                            this.links.changes.insert(id.clone(), diff);
                        }
                        None => {
                            this.links.changes.remove(&id);
                        }
                    }
                    let available = this.links.changes.contains_key(&id);
                    if let Some(pane) = this.file_panes.get(&id) {
                        pane.update(cx, |pane, cx| pane.set_changes_available(available, cx));
                    }
                }
            });
        }));
    }

    /// One pane per open comparison tab, over its file tab's pane; a
    /// comparison whose file tab is gone closes.
    pub(super) fn sync_compare_panes(&mut self, cx: &mut Context<Self>) {
        let (open, active) = {
            let tabs = self.store.read(cx).tabs(cx);
            let open: Vec<CompareTab> = tabs
                .items()
                .iter()
                .filter_map(|t| match t {
                    Tab::Compare(c) => Some(c.clone()),
                    _ => None,
                })
                .collect();
            let active = match tabs.active() {
                Some(TabKey::Compare(id)) => Some(id.clone()),
                _ => None,
            };
            (open, active)
        };
        let ids: Vec<String> = open.iter().map(CompareTab::id).collect();
        self.links.compare_panes.retain(|id, _| ids.contains(id));
        for compare in open {
            let id = compare.id();
            if !self.links.compare_panes.contains_key(&id) {
                let Some(file) = self.file_panes.get(&compare.file_id()).cloned() else {
                    let (store, key) = (self.store.clone(), TabKey::Compare(id));
                    cx.defer(move |cx| store.update(cx, |s, cx| s.close_tab(&key, cx)));
                    continue;
                };
                let store = self.store.clone();
                let pane = cx.new(|cx| ComparePane::new(compare, file, store, cx));
                self.links.compare_panes.insert(id.clone(), pane);
            }
            let is_active = active.as_deref() == Some(id.as_str());
            self.links.compare_panes[&id].update(cx, |pane, cx| pane.set_active(is_active, cx));
        }
    }
}
