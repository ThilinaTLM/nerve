//! The git workspace snapshot of the selected project, shared by the status
//! bar and the Git Changes and Files panels.
//!
//! Like the web's `holdGitWorkspace({ visible: true })` for the active
//! project: the model declares the watch on the workbench session (again on
//! each reconnect), reads the snapshot, and re-reads it on
//! `git.workspace.changed` when the notice is newer than what it holds.

use gpui::{Context, Entity, EventEmitter, Task};
use nerve_client::contracts::operations::{
    GitProjectFilesStatusGet, GitWorkspaceSnapshotGet, GitWorkspaceWatchClear,
    GitWorkspaceWatchSync,
};
use nerve_client::contracts::{
    GitProjectFilesStatusGetParams, GitProjectFilesStatusGetResult, GitWorkspaceChangedNotice,
    GitWorkspaceSnapshotGetParams, GitWorkspaceSnapshotGetResult, GitWorkspaceWatchClearParams,
    GitWorkspaceWatchSyncParams,
};
use nerve_client::{Client, ClientError};

use crate::hub::{Hub, HubEvent};
use crate::project_index::ProjectIndex;

/// One repository's summary in the snapshot.
pub use nerve_client::contracts::GitWorkspaceSnapshotGetResultSummariesItem as GitRepo;

/// What dependants (the files model) react to.
pub enum GitEvent {
    /// `git.workspace.changed` for the watched project: files may have
    /// changed status, whether or not the snapshot needed a re-read.
    Changed { project_id: String },
}

impl EventEmitter<GitEvent> for GitWorkspace {}

pub struct GitWorkspace {
    workbench: Client,
    /// The project whose git summaries this session watches.
    project: Option<String>,
    snapshot: Option<GitWorkspaceSnapshotGetResult>,
    task: Option<Task<()>>,
}

impl GitWorkspace {
    /// Follows `hub`: its selected project, workbench (re)connects and
    /// notices.
    pub fn new(
        hub: &Entity<Hub>,
        index: &Entity<ProjectIndex>,
        workbench: Client,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(index, |this, index, cx| {
            let project = index.read(cx).selected().map(str::to_string);
            this.sync(project, false, cx);
        })
        .detach();
        cx.subscribe(hub, |this, hub, event, cx| match event {
            HubEvent::WorkbenchConnected => {
                // Watches belong to the workbench session: declare them again.
                let project = hub.read(cx).selected_project(cx).map(str::to_string);
                this.sync(project, true, cx);
            }
            HubEvent::WorkbenchNotice { event_type, data }
                if event_type == "git.workspace.changed" =>
            {
                this.changed(data, cx)
            }
            _ => {}
        })
        .detach();
        Self {
            workbench,
            project: None,
            snapshot: None,
            task: None,
        }
    }

    pub fn snapshot(&self) -> Option<&GitWorkspaceSnapshotGetResult> {
        self.snapshot.as_ref()
    }

    /// Watches `project` (clearing the previous project's watch) and reads
    /// its snapshot. Without `force`, the same project is left alone.
    pub fn sync(&mut self, project: Option<String>, force: bool, cx: &mut Context<Self>) {
        if project == self.project && !force {
            return;
        }
        let previous = std::mem::replace(&mut self.project, project.clone());
        if previous != project {
            self.snapshot = None;
            cx.notify();
        }
        let workbench = self.workbench.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous.filter(|p| Some(p) != project.as_ref()) {
                let params = GitWorkspaceWatchClearParams {
                    project_id: previous,
                };
                let _ = workbench.request::<GitWorkspaceWatchClear>(&params).await;
            }
            let Some(project_id) = project else {
                return;
            };
            let params = GitWorkspaceWatchSyncParams {
                project_id: project_id.clone(),
                visible: true,
                detail: Vec::new(),
                hint: None,
            };
            if let Err(e) = workbench.request::<GitWorkspaceWatchSync>(&params).await {
                log::debug!("git.workspace.watch.sync: {e}");
            }
            let snapshot = workbench
                .request::<GitWorkspaceSnapshotGet>(&GitWorkspaceSnapshotGetParams { project_id })
                .await;
            let _ = this.update(cx, |this, cx| this.apply(snapshot, cx));
        }));
    }

    /// "May select soon" (hover, focus): asks the daemon to warm `repo`'s
    /// detail at low priority.
    pub fn hint(&mut self, repo: String, cx: &mut Context<Self>) {
        let Some(project_id) = self.project.clone() else {
            return;
        };
        let workbench = self.workbench.clone();
        cx.spawn(async move |_, _| {
            let params = GitWorkspaceWatchSyncParams {
                project_id,
                visible: true,
                detail: Vec::new(),
                hint: Some(repo),
            };
            if let Err(e) = workbench.request::<GitWorkspaceWatchSync>(&params).await {
                log::debug!("git.workspace.watch.sync (hint): {e}");
            }
        })
        .detach();
    }

    /// Reads the snapshot again (after a mutation of the repository).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.read(cx);
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(project_id) = self.project.clone() else {
            return;
        };
        let workbench = self.workbench.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let snapshot = workbench
                .request::<GitWorkspaceSnapshotGet>(&GitWorkspaceSnapshotGetParams { project_id })
                .await;
            let _ = this.update(cx, |this, cx| this.apply(snapshot, cx));
        }));
    }

    fn apply(
        &mut self,
        snapshot: Result<GitWorkspaceSnapshotGetResult, ClientError>,
        cx: &mut Context<Self>,
    ) {
        match snapshot {
            Ok(snapshot) if Some(&snapshot.project_id) == self.project.as_ref() => {
                self.snapshot = Some(snapshot);
                cx.notify();
            }
            Ok(_) => {}
            Err(e) => log::debug!("git.workspace.snapshot.get: {e}"),
        }
    }

    fn changed(&mut self, data: &serde_json::Value, cx: &mut Context<Self>) {
        let Ok(change) = serde_json::from_value::<GitWorkspaceChangedNotice>(data.clone()) else {
            return;
        };
        if Some(&change.project_id) != self.project.as_ref() {
            return;
        }
        let held = self.snapshot.as_ref();
        let stale = held.is_none_or(|g| !g.loaded || g.revision < change.revision);
        if stale && (!change.repos.is_empty() || held.is_none_or(|g| !g.loaded)) {
            self.read(cx);
        }
        cx.emit(GitEvent::Changed {
            project_id: change.project_id,
        });
    }
}

/// How often a superseded read is asked for before giving up.
const SUPERSEDED_ATTEMPTS: usize = 3;

/// Reads the per-file git status of `project_id`. A read that a newer daemon
/// refresh replaced is asked again; `None` when every attempt was replaced,
/// so the caller keeps what it shows.
pub async fn read_files_status(
    workbench: &Client,
    project_id: &str,
    refresh: bool,
) -> Option<Result<GitProjectFilesStatusGetResult, ClientError>> {
    let params = GitProjectFilesStatusGetParams {
        project_id: project_id.to_string(),
        refresh,
    };
    for _ in 0..SUPERSEDED_ATTEMPTS {
        let result = workbench.request::<GitProjectFilesStatusGet>(&params).await;
        if !result.as_ref().is_err_and(is_superseded) {
            return Some(result);
        }
    }
    None
}

/// The daemon replaced this read with a newer one (`Git refresh superseded`,
/// reported as an `InternalError` with no dedicated code). Not a failure.
fn is_superseded(error: &ClientError) -> bool {
    matches!(error, ClientError::Protocol { message, .. }
        if message.contains("Git refresh superseded"))
}

#[cfg(test)]
#[path = "tests/git.rs"]
mod tests;
