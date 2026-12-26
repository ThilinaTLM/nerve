//! A Git file diff in a centre tab (the web's `GitDiffPane` /
//! `diff-tabs.svelte.ts`): reads `git.file.diff.get` for one file's area and
//! feeds a [`DiffView`]. Reloads on `git.workspace.changed`, keeping the
//! diff up while it does.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Task, Window, div,
};
use nerve_client::contracts::operations::GitFileDiffGet;
use nerve_client::contracts::{
    GitFileDiffGetParams, GitFileDiffGetParamsArea, GitFileDiffGetResult,
};

use crate::diff_view::{DiffContent, DiffInput, DiffState, DiffView, DiffViewEvent};
use crate::git::GitEvent;
use crate::hub::{Hub, HubEvent};

/// The tab's identity within a project's session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitDiffTab {
    /// The repository's path in the project (`.` for a root repository).
    pub repo: String,
    /// Relative to the repository.
    pub path: String,
    pub staged: bool,
}

impl GitDiffTab {
    /// The tab key's id: one tab per file and area, like the web's
    /// `encodeDiffTabId`.
    pub fn id(&self) -> String {
        format!(
            "{}:{}:{}",
            if self.staged { "staged" } else { "unstaged" },
            self.repo,
            self.path
        )
    }

    /// The file's path in the project: the repository's path, then the
    /// file's.
    pub fn project_path(&self) -> String {
        if self.repo == "." || self.repo.is_empty() {
            self.path.clone()
        } else {
            format!("{}/{}", self.repo.trim_end_matches('/'), self.path)
        }
    }

    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn tooltip(&self) -> String {
        let area = if self.staged { "staged" } else { "unstaged" };
        if self.repo == "." || self.repo.is_empty() {
            format!("{} ({area})", self.path)
        } else {
            format!("{}/{} ({area})", self.repo, self.path)
        }
    }
}

pub struct GitDiffPane {
    tab: GitDiffTab,
    project: String,
    hub: Entity<Hub>,
    view: Entity<DiffView>,
    loaded: bool,
    active: bool,
    /// A change arrived while the tab was in the background.
    stale: bool,
    task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl GitDiffPane {
    pub fn new(tab: GitDiffTab, project: String, hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let view = cx.new(|cx| DiffView::new(format!("git-diff-{}", tab.id()), cx));
        view.update(cx, |view, cx| view.set_can_open_file(true, cx));
        let git = hub.read(cx).git.clone();
        let subscriptions = vec![
            cx.subscribe(&view, |this, _, event: &DiffViewEvent, cx| match event {
                DiffViewEvent::Retry => this.load(cx),
                DiffViewEvent::OpenFile { line } => {
                    crate::files::open::open_path(&this.tab.project_path(), Some(*line), cx)
                }
            }),
            cx.subscribe(&git, |this, _, event: &GitEvent, cx| {
                let GitEvent::Changed { project_id } = event;
                if *project_id == this.project {
                    if this.active {
                        this.load(cx);
                    } else {
                        this.stale = true;
                    }
                }
            }),
            cx.subscribe(&hub, |this, _, event: &HubEvent, cx| {
                if matches!(event, HubEvent::WorkbenchConnected) && this.active {
                    this.load(cx);
                }
            }),
        ];
        Self {
            tab,
            project,
            hub,
            view,
            loaded: false,
            active: false,
            stale: false,
            task: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn project(&self) -> &str {
        &self.project
    }

    /// The selected text, while the diff has the focus.
    pub fn selected_text(&self, window: &Window, cx: &gpui::App) -> Option<String> {
        self.view.read(cx).focused_selection(window, cx)
    }

    /// Only the active tab loads; one that was away reloads when shown.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        self.active = active;
        if active && (!self.loaded || self.stale) {
            self.load(cx);
        }
    }

    /// Reloads the diff (`Refresh` on its tab).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.load(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.stale = false;
        let first = !self.loaded;
        if first {
            self.view
                .update(cx, |view, cx| view.set_state(DiffState::Loading, cx));
        }
        let client = self.hub.read(cx).workbench.clone();
        let params = GitFileDiffGetParams {
            area: if self.tab.staged {
                GitFileDiffGetParamsArea::Staged
            } else {
                GitFileDiffGetParamsArea::Unstaged
            },
            path: self.tab.path.clone(),
            project_id: self.project.clone(),
            repo: self.tab.repo.clone(),
        };
        let staged = self.tab.staged;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = client.request::<GitFileDiffGet>(&params).await;
            let _ = this.update(cx, |this, cx| {
                let empty: SharedString =
                    format!("No {} changes", if staged { "staged" } else { "unstaged" }).into();
                match result {
                    Ok(diff) => {
                        this.loaded = true;
                        let (path, content) = match diff {
                            GitFileDiffGetResult::Variant0(text) => (
                                text.path,
                                DiffContent::Text {
                                    original: text.original,
                                    modified: text.modified,
                                },
                            ),
                            GitFileDiffGetResult::Variant1(binary) => {
                                (binary.path, DiffContent::Binary)
                            }
                        };
                        this.view.update(cx, |view, cx| {
                            view.set_state(
                                DiffState::Content(DiffInput {
                                    path,
                                    content,
                                    empty,
                                }),
                                cx,
                            )
                        });
                    }
                    Err(e) => {
                        let message: SharedString = e.to_string().into();
                        this.view.update(cx, |view, cx| {
                            if this.loaded {
                                view.set_refresh_error(Some(message), cx);
                            } else {
                                view.set_state(DiffState::Error(message), cx);
                            }
                        });
                    }
                }
            });
        }));
    }
}

impl Render for GitDiffPane {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        div().size_full().min_h_0().child(self.view.clone())
    }
}

#[cfg(test)]
#[path = "tests/git_diff.rs"]
mod tests;
