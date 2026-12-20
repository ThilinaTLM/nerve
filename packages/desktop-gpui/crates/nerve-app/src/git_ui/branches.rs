//! One repository's branch list and branch operations: the state the branch
//! picker's popover and dialog share. Like the web's per-repository branch
//! state (`git-panel-mutations.svelte.ts`, `git-panel-refresh.svelte.ts`):
//! the list loads on first use, an operation marks its branch busy, and a
//! successful one drops the list so the next use reloads it.

use gpui::{Context, Entity, EventEmitter, Task};
use nerve_client::contracts::operations::{
    GitBranchCreate, GitBranchDelete, GitBranchSwitch, GitBranchesList,
};
use nerve_client::contracts::{
    GitBranchCreateParams, GitBranchDeleteParams, GitBranchSwitchParams, GitBranchesListParams,
};

use std::collections::HashMap;

use super::branch_model::{GitBranch, PrHeads, checked_out_elsewhere};
use crate::git::{GitRepo, GitWorkspace};
use crate::store::Store;

pub enum BranchesEvent {
    Switched,
    Created,
    Deleted,
    /// An operation failed: surfaced through the app's notifications.
    Failed {
        title: String,
        detail: String,
    },
    /// The owner should reload the pull request heads (branch badges).
    RefreshPullRequests,
    /// A pull request badge was chosen.
    OpenPullRequest(u64),
}

impl EventEmitter<BranchesEvent> for Branches {}

pub struct Branches {
    store: Entity<Store>,
    git: Entity<GitWorkspace>,
    project_id: String,
    /// The repository's path relative to the project.
    repo: String,
    branches: Vec<GitBranch>,
    loading: bool,
    /// A list was requested; an empty or failed one is requested again.
    requested: bool,
    pr_heads: Option<PrHeads>,
    loading_pr_heads: bool,
    switching: Option<String>,
    deleting: Option<String>,
    creating: bool,
    task: Option<Task<()>>,
}

impl Branches {
    pub fn new(
        store: Entity<Store>,
        git: Entity<GitWorkspace>,
        project_id: String,
        repo: String,
    ) -> Self {
        Self {
            store,
            git,
            project_id,
            repo,
            branches: Vec::new(),
            loading: false,
            requested: false,
            pr_heads: None,
            loading_pr_heads: false,
            switching: None,
            deleting: None,
            creating: false,
            task: None,
        }
    }

    /// The repository's summary and the branches its other worktrees have
    /// checked out, from the shared git snapshot.
    pub fn context(&self, cx: &gpui::App) -> Option<(GitRepo, HashMap<String, String>)> {
        let summaries = &self.git.read(cx).snapshot()?.summaries;
        let repo = summaries.iter().find(|r| r.relative_path == self.repo)?;
        Some((repo.clone(), checked_out_elsewhere(summaries, repo)))
    }

    pub fn branches(&self) -> &[GitBranch] {
        &self.branches
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn pr_heads(&self) -> Option<&PrHeads> {
        self.pr_heads.as_ref()
    }

    pub fn loading_pr_heads(&self) -> bool {
        self.loading_pr_heads
    }

    pub fn switching(&self) -> Option<&str> {
        self.switching.as_deref()
    }

    pub fn deleting(&self) -> Option<&str> {
        self.deleting.as_deref()
    }

    pub fn creating(&self) -> bool {
        self.creating
    }

    /// Repoints the model; the list is dropped when the repository changed.
    pub fn set_target(&mut self, project_id: &str, repo: &str, cx: &mut Context<Self>) {
        if self.project_id == project_id && self.repo == repo {
            return;
        }
        self.project_id = project_id.to_string();
        self.repo = repo.to_string();
        self.forget();
        self.pr_heads = None;
        cx.notify();
    }

    /// The open pull requests, from the PR snapshot (badges on branches).
    pub fn set_pr_heads(&mut self, heads: Option<PrHeads>, loading: bool, cx: &mut Context<Self>) {
        if self.pr_heads != heads || self.loading_pr_heads != loading {
            self.pr_heads = heads;
            self.loading_pr_heads = loading;
            cx.notify();
        }
    }

    fn forget(&mut self) {
        self.branches.clear();
        self.requested = false;
        self.task = None;
        self.loading = false;
    }

    /// Loads the list unless it was already requested and produced rows.
    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.requested || self.branches.is_empty() {
            self.load(cx);
        }
    }

    /// Reads the list again, and asks the owner to reload the PR badges.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.load(cx);
        cx.emit(BranchesEvent::RefreshPullRequests);
    }

    pub fn open_pull_request(&mut self, number: u64, cx: &mut Context<Self>) {
        cx.emit(BranchesEvent::OpenPullRequest(number));
    }

    /// Reads the list again.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.requested = true;
        self.loading = true;
        cx.notify();
        let client = self.store.read(cx).workbench.clone();
        let params = GitBranchesListParams {
            project_id: self.project_id.clone(),
            repo: self.repo.clone(),
        };
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = client.request::<GitBranchesList>(&params).await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(list) => this.branches = list.branches,
                    Err(e) => log::debug!("git.branches.list: {e}"),
                }
                cx.notify();
            });
        }));
    }

    /// Switches to `name` (a no-op for the current branch).
    pub fn switch(&mut self, branch: &GitBranch, cx: &mut Context<Self>) {
        if branch.current || self.switching.is_some() {
            return;
        }
        let name = branch.name.clone();
        self.switching = Some(name.clone());
        cx.notify();
        let client = self.store.read(cx).workbench.clone();
        let params = GitBranchSwitchParams {
            name: name.clone(),
            project_id: self.project_id.clone(),
            repo: self.repo.clone(),
        };
        cx.spawn(async move |this, cx| {
            let result = client.request::<GitBranchSwitch>(&params).await;
            let _ = this.update(cx, |this, cx| {
                this.switching = None;
                this.finish(
                    "Switch branch failed",
                    result.map(drop),
                    BranchesEvent::Switched,
                    cx,
                );
            });
        })
        .detach();
    }

    /// Creates `name` from the current branch and switches to it.
    pub fn create(&mut self, name: &str, cx: &mut Context<Self>) {
        let name = name.trim().to_string();
        if name.is_empty() || self.creating {
            return;
        }
        self.creating = true;
        cx.notify();
        let client = self.store.read(cx).workbench.clone();
        let params = GitBranchCreateParams {
            name: name.clone(),
            project_id: self.project_id.clone(),
            repo: self.repo.clone(),
        };
        cx.spawn(async move |this, cx| {
            let result = client.request::<GitBranchCreate>(&params).await;
            let _ = this.update(cx, |this, cx| {
                this.creating = false;
                this.finish(
                    "Create branch failed",
                    result.map(drop),
                    BranchesEvent::Created,
                    cx,
                );
            });
        })
        .detach();
    }

    /// Deletes a local branch that is neither current nor remote.
    pub fn delete(&mut self, branch: &GitBranch, cx: &mut Context<Self>) {
        if branch.current || branch.remote || self.deleting.is_some() {
            return;
        }
        let name = branch.name.clone();
        self.deleting = Some(name.clone());
        cx.notify();
        let client = self.store.read(cx).workbench.clone();
        let params = GitBranchDeleteParams {
            name: name.clone(),
            project_id: self.project_id.clone(),
            repo: self.repo.clone(),
        };
        cx.spawn(async move |this, cx| {
            let result = client.request::<GitBranchDelete>(&params).await;
            let _ = this.update(cx, |this, cx| {
                this.deleting = None;
                this.finish(
                    "Delete branch failed",
                    result.map(drop),
                    BranchesEvent::Deleted,
                    cx,
                );
                if !this.requested {
                    this.load(cx);
                }
            });
        })
        .detach();
    }

    /// A success drops the list and re-reads the workspace; a failure is
    /// reported.
    fn finish(
        &mut self,
        failure_title: &str,
        result: Result<(), nerve_client::ClientError>,
        success: BranchesEvent,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(()) => {
                self.forget();
                self.git.update(cx, |git, cx| git.refresh(cx));
                cx.emit(success);
            }
            Err(e) => cx.emit(BranchesEvent::Failed {
                title: failure_title.to_string(),
                detail: e.to_string(),
            }),
        }
        cx.notify();
    }
}
