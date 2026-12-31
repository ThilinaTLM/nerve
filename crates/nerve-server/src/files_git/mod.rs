//! The file and git services: how they are built, the operations they
//! register and what closes with a connection or with the server.

mod adapters;
mod effects;
mod routes;
mod surface;

pub use surface::Surface;

use std::sync::{Arc, OnceLock};

use nerve_contracts::ApiError;
use nerve_contracts::operations::{
    FilesystemProjectMonitorClear, FilesystemProjectMonitorSync, FilesystemProjectRefresh,
};
use nerve_git::git::read::ReaderLaunch;
use nerve_git::lanes::GitLanes;
use nerve_protocol::ports::{Ctx, OperationRegistry, Register, RegisterError};
use nerve_storage::db::Db;
use nerve_workspace::ServiceError;
use nerve_workspace::activity::Activities;
use nerve_workspace::files::search::PathIndexes;
use nerve_workspace::git::background_fetch::{FetchHooks, GitBackgroundFetch, jitter};
use nerve_workspace::git::issue_sync::IssueSync;
use nerve_workspace::git::operations::GitOperations;
use nerve_workspace::git::pr_sync::PrSyncService;
use nerve_workspace::git::read_notices::GitReadNotices;
use nerve_workspace::git::reporting::{MutationReporting, ReportedRepositories};
use nerve_workspace::git::sync::GitWorkspaceSync;
use nerve_workspace::git::{GitObservers, GitService};
use nerve_workspace::github::budget::Budgets;
use nerve_workspace::handlers::git::GitHandlers;
use nerve_workspace::monitoring::{WorkspaceMonitor, native_source};
use nerve_workspace::ports::{Notices, Projects};
use serde_json::json;

use self::adapters::InboxNotices;
use self::effects::{CreatedReferences, Monitored, SyncEffects};
use crate::effects::Effects;
use crate::ws::hub::Hub;

pub use self::adapters::{Remotes, StoredProjects};

/// The git service, which others need before the rest of this area exists.
pub fn git_service(db: Db) -> std::io::Result<GitService> {
    // Git metadata is read in a child of this program.
    let reader = ReaderLaunch {
        program: std::env::current_exe()?.to_string_lossy().into_owned(),
        args: vec![crate::cli::GIT_READER.to_owned()],
    };
    let projects: Arc<dyn Projects> = Arc::new(StoredProjects(db));
    Ok(GitService::new(
        projects,
        GitLanes::process(),
        reader,
        GitObservers::default(),
    ))
}

pub struct FilesGit {
    git: GitService,
    monitor: WorkspaceMonitor,
    indexes: PathIndexes,
    sync: GitWorkspaceSync,
    operations: GitOperations,
    pr_sync: PrSyncService,
    issue_sync: IssueSync,
    background_fetch: GitBackgroundFetch,
}

fn failed(error: ServiceError) -> ApiError {
    ApiError::new(error.status, error.code, error.message)
}

fn shaped<T: serde::de::DeserializeOwned>(value: impl serde::Serialize) -> Result<T, ApiError> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(|error| ApiError::internal(error.to_string()))
}

fn owner(ctx: &Ctx) -> Result<String, ApiError> {
    ctx.monitor_owner
        .clone()
        .ok_or_else(|| ApiError::internal("Filesystem monitoring requires a live protocol session"))
}

fn register_monitor(
    registry: &mut dyn OperationRegistry,
    monitor: &WorkspaceMonitor,
    git: &GitService,
) -> Result<(), RegisterError> {
    let (held, projects) = (monitor.clone(), git.clone());
    registry.handle::<FilesystemProjectMonitorSync, _, _>(move |ctx, params| {
        let (monitor, git) = (held.clone(), projects.clone());
        async move {
            let project = git
                .project(&params.project_id)
                .map_err(|error| failed(error.into_service()))?;
            let synced = monitor
                .sync_project(
                    &owner(&ctx)?,
                    &project.id,
                    project.directory.as_ref(),
                    &params.directories,
                )
                .await;
            shaped(synced.map_err(failed)?)
        }
    })?;
    let held = monitor.clone();
    registry.handle::<FilesystemProjectMonitorClear, _, _>(move |ctx, params| {
        let monitor = held.clone();
        async move {
            let owner = owner(&ctx)?;
            let cleared = monitor.clear_project(&owner, &params.project_id);
            cleared.await.map_err(failed)?;
            shaped(json!({ "active": false, "degraded": false, "watchedDirectoryCount": 0 }))
        }
    })?;
    let held = monitor.clone();
    registry.handle::<FilesystemProjectRefresh, _, _>(move |_, params| {
        let monitor = held.clone();
        async move {
            let refreshed = monitor.request_project_refresh(&params.project_id).await;
            shaped(refreshed.map_err(failed)?)
        }
    })?;
    Ok(())
}

impl FilesGit {
    /// Builds the services over `git` and registers their operations.
    pub fn start(
        registry: &mut dyn OperationRegistry,
        git: GitService,
        notices: Arc<dyn Notices>,
        activities: &Activities,
        indexes: PathIndexes,
    ) -> Result<Self, RegisterError> {
        let activities = Arc::new(activities.clone());
        let budgets = Budgets::default();
        let source = Arc::new(git.clone());
        let pr_sync = PrSyncService::new(source.clone(), notices.clone(), budgets.clone());
        let issue_sync = IssueSync::new(source, notices.clone(), budgets);
        // The monitor tells the sync of changes; the sync sets the monitor's watches.
        let late_sync = Arc::new(OnceLock::new());
        let monitor = WorkspaceMonitor::new(
            native_source(),
            Arc::new(Monitored::start(
                git.clone(),
                pr_sync.clone(),
                late_sync.clone(),
                indexes.clone(),
            )),
            notices.clone(),
        );
        let names = git.clone();
        let read_notices =
            GitReadNotices::new(Arc::new(InboxNotices(activities.clone())), move |project| {
                names.project(project).ok().map(|project| project.name)
            });
        let sync = GitWorkspaceSync::new(
            Arc::new(git.clone()),
            Arc::new(monitor.clone()),
            notices,
            Arc::new(SyncEffects {
                pr_sync: pr_sync.clone(),
                read_notices,
            }),
        );
        let _ = late_sync.set(sync.clone());
        let reporting = MutationReporting::new(
            Arc::new(git.clone()),
            activities.clone(),
            effects::mutated(sync.clone(), pr_sync.clone()),
        );
        let operations = GitOperations::new(
            Arc::new(ReportedRepositories::new(git.clone(), reporting.clone())),
            activities,
            None,
        );
        GitHandlers {
            git: git.clone(),
            reporting,
            operations: operations.clone(),
            sync: sync.clone(),
            pr_sync: pr_sync.clone(),
            issue_sync: issue_sync.clone(),
        }
        .register(registry)?;
        register_monitor(registry, &monitor, &git)?;
        let (candidates, dirty, signalled) = (sync.clone(), sync.clone(), pr_sync.clone());
        let background_fetch = GitBackgroundFetch::start(
            Arc::new(git.clone()),
            FetchHooks {
                candidates: Box::new(move || candidates.background_fetch_candidates()),
                moved: Box::new(move |members| {
                    for member in members {
                        dirty.mark_dirty(&member.project_id, &member.repo, false);
                        signalled.signal(&member.project_id, &member.repo, None);
                    }
                }),
                random: jitter(),
            },
        );
        Ok(Self {
            git,
            monitor,
            indexes,
            sync,
            operations,
            pr_sync,
            issue_sync,
            background_fetch,
        })
    }

    pub fn pr_sync(&self) -> PrSyncService {
        self.pr_sync.clone()
    }

    pub fn issue_sync(&self) -> IssueSync {
        self.issue_sync.clone()
    }

    /// Connects what happens elsewhere in the server to these services.
    pub fn couple(self: &Arc<Self>, hub: &Hub, effects: &Effects) {
        let git = self.git.clone();
        effects.on_project_deleted(move |project| git.invalidate_project_reads(project, false));
        let services = Arc::downgrade(self);
        hub.on_removed(move |owner| {
            if let Some(services) = services.upgrade() {
                services.release_connection(owner);
            }
        });
        let references = CreatedReferences::start(
            self.git.clone(),
            self.pr_sync.clone(),
            self.issue_sync.clone(),
        );
        hub.on_summary(move |summary| {
            references.observe(&summary.project_id, &summary.references);
        });
    }

    /// Releases what a connection asked for. No failure stops the others.
    fn release_connection(&self, owner: &str) {
        self.pr_sync.release_owner(owner);
        self.issue_sync.release_owner(owner);
        self.sync.release_owner(owner);
        let (monitor, owner) = (self.monitor.clone(), owner.to_owned());
        tokio::spawn(async move {
            if let Err(error) = monitor.release_owner(&owner).await {
                tracing::warn!(%error, "file watches were not released");
            }
        });
    }

    /// What produces changes stops before what it reads through.
    pub async fn shutdown(&self) {
        self.background_fetch.close().await;
        self.sync.close().await;
        self.operations.close().await;
        self.pr_sync.close().await;
        self.issue_sync.close().await;
        self.monitor.close().await;
        self.indexes.close_all();
        self.git.close().await;
    }
}
