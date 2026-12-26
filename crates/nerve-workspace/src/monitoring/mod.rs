//! Which project trees and repositories the connections want watched, and what
//! their changes mean.

mod notice;
mod port;

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nerve_contracts::{FilesystemProjectMonitorSyncResult, FilesystemProjectRefreshResult};
use nerve_files::monitor::{ChangeNotice, MonitorDiagnostics, ScopeKind, ScopeSpec, ScopeState};
use serde_json::json;
use tokio::sync::{Mutex, mpsc};

pub use notice::{ScopeClass, is_uncertain_poll, remote_ref_branches, touches_worktree_entries};
pub use port::{ChangeSource, OpenedSource, SourceFactory, native_source};

use crate::ServiceError;
use crate::ports::Notices;

const PROJECT_POLL: Duration = Duration::from_secs(20);
const REPOSITORY_POLL: Duration = Duration::from_secs(10);
const ESCAPES: &str = "Monitor directory escapes the project root";
const CLOSED: &str = "Workspace monitor is closed";

/// Who acts on changes. Calls come one at a time and in notice order.
pub trait MonitorObserver: Send + Sync {
    /// A project notice is about to be published; `uncertain` must not drop
    /// cached reads.
    fn project_notice(&self, _project_id: &str, _uncertain: bool) {}
    /// Project files changed: relative paths, or `None` to rescan everything.
    fn project_paths_changed(&self, _project_id: &str, _paths: Option<&[String]>) {}
    fn remote_refs_changed(&self, _project_id: &str, _repo: &str, _branches: &[String]) {}
    fn repository_changed(&self, _repository: &Path, _uncertain: bool) {}
    fn repository_notice(
        &self,
        _project_id: &str,
        _repo: &str,
        _uncertain: bool,
        _worktrees_changed: bool,
    ) {
    }
}

#[derive(Clone)]
struct ProjectDemand {
    project_id: String,
    root: PathBuf,
    directories: Vec<String>,
}

#[derive(Clone)]
struct RepositoryDemand {
    project_id: String,
    repo: String,
    directory: PathBuf,
}

impl RepositoryDemand {
    fn is(&self, project_id: &str, repo: &str) -> bool {
        self.project_id == project_id && self.repo == repo
    }
}

fn project_scope(project_id: &str) -> String {
    format!("project:{project_id}")
}

fn repository_scope(project_id: &str, repo: &str) -> String {
    format!("git:{}", json!([project_id, repo]))
}

#[derive(Default)]
struct State {
    projects_by_owner: Vec<(String, Vec<ProjectDemand>)>,
    repositories_by_owner: Vec<(String, Vec<RepositoryDemand>)>,
    /// The union of the demands, as last synced.
    projects: Vec<ProjectDemand>,
    repositories: Vec<RepositoryDemand>,
    /// Projects whose recursive watch is healthy, so that its polls prove nothing.
    healthy_trees: HashSet<String>,
    tree_unavailable: bool,
    source: Option<Arc<dyn ChangeSource>>,
    closed: bool,
}

fn demands<'a, T>(all: &'a mut Vec<(String, Vec<T>)>, owner: &str) -> &'a mut Vec<T> {
    let at = all
        .iter()
        .position(|(name, _)| name == owner)
        .unwrap_or_else(|| {
            all.push((owner.to_owned(), Vec::new()));
            all.len() - 1
        });
    &mut all[at].1
}

struct Inner {
    factory: SourceFactory,
    observer: Arc<dyn MonitorObserver>,
    notices: Arc<dyn Notices>,
    /// Held over each change, so that changes apply in order.
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct WorkspaceMonitor {
    inner: Arc<Inner>,
}

fn failed(message: String) -> ServiceError {
    ServiceError::internal(message)
}

fn lexical(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

fn is_missing(error: &std::io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// The canonical root and the existing directories below it, the root first.
fn normalize_directories(
    project: &Path,
    directories: &[String],
) -> Result<(PathBuf, Vec<String>), ServiceError> {
    let root = nerve_compat::path::realpath(project)?;
    let mut result = vec![String::new()];
    for raw in directories {
        let value = raw.replace('\\', "/");
        // As the reference: any leading dot goes, with its slash.
        let value = value.strip_prefix('.').map_or(value.as_str(), |rest| {
            rest.strip_prefix('/').unwrap_or(rest)
        });
        let value = value.strip_suffix('/').unwrap_or(value);
        let target = lexical(&root.join(value));
        if !target.starts_with(&root) {
            return Err(failed(ESCAPES.into()));
        }
        let canonical = match nerve_compat::path::realpath(&target) {
            Ok(canonical) => canonical,
            Err(error) if is_missing(&error) => continue,
            Err(error) => return Err(error.into()),
        };
        let Some(relative) = notice::inside(&root, &canonical) else {
            return Err(failed(ESCAPES.into()));
        };
        match std::fs::symlink_metadata(&target) {
            Ok(info) if info.is_dir() => {}
            Ok(_) => continue,
            Err(error) if is_missing(&error) => continue,
            Err(error) => return Err(error.into()),
        }
        if !result.contains(&relative) {
            result.push(relative);
        }
    }
    Ok((root, result))
}

impl WorkspaceMonitor {
    pub fn new(
        factory: SourceFactory,
        observer: Arc<dyn MonitorObserver>,
        notices: Arc<dyn Notices>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                factory,
                observer,
                notices,
                state: Mutex::default(),
            }),
        }
    }

    fn source(&self, state: &mut State) -> Result<Arc<dyn ChangeSource>, ServiceError> {
        if state.closed {
            return Err(failed(CLOSED.into()));
        }
        if let Some(source) = &state.source {
            return Ok(source.clone());
        }
        let (source, notices) = (self.inner.factory)().map_err(failed)?;
        state.source = Some(source.clone());
        self.pump(notices);
        Ok(source)
    }

    fn pump(&self, mut notices: mpsc::UnboundedReceiver<ChangeNotice>) {
        let inner = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            while let Some(notice) = notices.recv().await {
                let Some(inner) = inner.upgrade() else { return };
                WorkspaceMonitor { inner }.on_notice(notice).await;
            }
        });
    }

    pub async fn sync_project(
        &self,
        owner: &str,
        project_id: &str,
        directory: &Path,
        directories: &[String],
    ) -> Result<FilesystemProjectMonitorSyncResult, ServiceError> {
        let mut state = self.inner.state.lock().await;
        if state.closed {
            return Err(failed(CLOSED.into()));
        }
        let (directory, directories) = (directory.to_path_buf(), directories.to_vec());
        let (root, directories) =
            tokio::task::spawn_blocking(move || normalize_directories(&directory, &directories))
                .await
                .map_err(|error| failed(error.to_string()))??;
        let demand = ProjectDemand {
            project_id: project_id.to_owned(),
            root,
            directories,
        };
        let owned = demands(&mut state.projects_by_owner, owner);
        match owned.iter_mut().find(|old| old.project_id == project_id) {
            Some(old) => *old = demand,
            None => owned.push(demand),
        }
        let states = self.rebuild_projects(&mut state).await?;
        let synced = states.get(project_id);
        Ok(FilesystemProjectMonitorSyncResult {
            active: state.projects.iter().any(|p| p.project_id == project_id),
            degraded: synced.is_some_and(|state| state.degraded),
            watched_directory_count: synced.map_or(0, |state| state.watched_paths as u64),
        })
    }

    pub async fn clear_project(&self, owner: &str, project_id: &str) -> Result<(), ServiceError> {
        let mut state = self.inner.state.lock().await;
        let Some((_, owned)) = state
            .projects_by_owner
            .iter_mut()
            .find(|(name, _)| name == owner)
        else {
            return Ok(());
        };
        let before = owned.len();
        owned.retain(|demand| demand.project_id != project_id);
        if owned.len() == before {
            return Ok(());
        }
        state
            .projects_by_owner
            .retain(|(_, owned)| !owned.is_empty());
        self.rebuild_projects(&mut state).await?;
        Ok(())
    }

    /// Replaces the owner's repository watches of one project in one rebuild.
    /// Answers per watched repository whether its watch is degraded.
    pub async fn set_repositories(
        &self,
        owner: &str,
        project_id: &str,
        repositories: Vec<(String, PathBuf)>,
    ) -> Result<HashMap<String, bool>, ServiceError> {
        let mut state = self.inner.state.lock().await;
        if state.closed {
            return Err(failed(CLOSED.into()));
        }
        let resolved: Vec<RepositoryDemand> = tokio::task::spawn_blocking({
            let project_id = project_id.to_owned();
            move || {
                repositories
                    .into_iter()
                    // A vanished repository is simply not watched.
                    .filter_map(|(repo, directory)| {
                        Some(RepositoryDemand {
                            project_id: project_id.clone(),
                            repo,
                            directory: nerve_compat::path::realpath(directory).ok()?,
                        })
                    })
                    .collect()
            }
        })
        .await
        .map_err(|error| failed(error.to_string()))?;
        let owned = demands(&mut state.repositories_by_owner, owner);
        owned.retain(|demand| demand.project_id != project_id);
        for demand in &resolved {
            owned.retain(|old| !old.is(&demand.project_id, &demand.repo));
            owned.push(demand.clone());
        }
        state
            .repositories_by_owner
            .retain(|(_, owned)| !owned.is_empty());
        let states = self.rebuild_repositories(&mut state).await?;
        Ok(resolved
            .into_iter()
            .filter_map(|demand| {
                let synced = states.get(&repository_scope(project_id, &demand.repo))?;
                Some((demand.repo, synced.degraded))
            })
            .collect())
    }

    /// Drops every repository watch the owner holds for the project.
    pub async fn clear_repositories(
        &self,
        owner: &str,
        project_id: &str,
    ) -> Result<(), ServiceError> {
        let mut state = self.inner.state.lock().await;
        let Some((_, owned)) = state
            .repositories_by_owner
            .iter_mut()
            .find(|(name, _)| name == owner)
        else {
            return Ok(());
        };
        let before = owned.len();
        owned.retain(|demand| demand.project_id != project_id);
        let removed = owned.len() != before;
        state
            .repositories_by_owner
            .retain(|(_, owned)| !owned.is_empty());
        if removed {
            self.rebuild_repositories(&mut state).await?;
        }
        Ok(())
    }

    /// Re-scans a monitored project; inactive when no client monitors it.
    pub async fn request_project_refresh(
        &self,
        project_id: &str,
    ) -> Result<FilesystemProjectRefreshResult, ServiceError> {
        let mut state = self.inner.state.lock().await;
        if state.closed {
            return Err(failed(CLOSED.into()));
        }
        if !state.projects.iter().any(|p| p.project_id == project_id) {
            return Ok(FilesystemProjectRefreshResult {
                active: false,
                generation: 0,
            });
        }
        let source = self.source(&mut state)?;
        let generation = source
            .request_refresh(project_scope(project_id))
            .await
            .map_err(failed)?;
        Ok(FilesystemProjectRefreshResult {
            active: true,
            generation,
        })
    }

    /// The connection is gone.
    pub async fn release_owner(&self, owner: &str) -> Result<(), ServiceError> {
        let mut state = self.inner.state.lock().await;
        let projects = state.projects_by_owner.len();
        state.projects_by_owner.retain(|(name, _)| name != owner);
        let repositories = state.repositories_by_owner.len();
        state
            .repositories_by_owner
            .retain(|(name, _)| name != owner);
        if state.projects_by_owner.len() != projects {
            self.rebuild_projects(&mut state).await?;
        }
        if state.repositories_by_owner.len() != repositories {
            self.rebuild_repositories(&mut state).await?;
        }
        Ok(())
    }

    pub async fn diagnostics(&self) -> MonitorDiagnostics {
        let source = self.inner.state.lock().await.source.clone();
        match source {
            Some(source) => source.diagnostics().await,
            None => MonitorDiagnostics::default(),
        }
    }

    pub async fn close(&self) {
        let source = {
            let mut state = self.inner.state.lock().await;
            if state.closed {
                return;
            }
            *state = State {
                closed: true,
                source: state.source.take(),
                ..State::default()
            };
            state.source.take()
        };
        if let Some(source) = source {
            source.close().await;
        }
    }

    async fn rebuild_projects(
        &self,
        state: &mut State,
    ) -> Result<HashMap<String, ScopeState>, ServiceError> {
        let mut union: Vec<ProjectDemand> = Vec::new();
        for demand in state.projects_by_owner.iter().flat_map(|(_, owned)| owned) {
            match union.iter_mut().find(|p| p.project_id == demand.project_id) {
                Some(resource) => {
                    for directory in &demand.directories {
                        if !resource.directories.contains(directory) {
                            resource.directories.push(directory.clone());
                        }
                    }
                }
                None => union.push(demand.clone()),
            }
        }
        let previous = std::mem::replace(&mut state.projects, union.clone());
        for gone in previous
            .iter()
            .filter(|old| !union.iter().any(|p| p.project_id == old.project_id))
        {
            let source = self.source(state)?;
            source
                .remove(project_scope(&gone.project_id))
                .await
                .map_err(failed)?;
        }
        let mut states = HashMap::new();
        state.healthy_trees.clear();
        for resource in union {
            if let Some(tree) = self.sync_tree(state, &resource).await? {
                if !tree.degraded {
                    state.healthy_trees.insert(resource.project_id.clone());
                }
                states.insert(resource.project_id, tree);
                continue;
            }
            let paths = resource
                .directories
                .iter()
                .map(|path| lexical(&resource.root.join(path)))
                .collect();
            let synced = self
                .source(state)?
                .sync(ScopeSpec {
                    id: project_scope(&resource.project_id),
                    kind: ScopeKind::Directories,
                    paths,
                    poll_interval: PROJECT_POLL,
                })
                .await
                .map_err(failed)?;
            states.insert(resource.project_id, synced);
        }
        Ok(states)
    }

    /// The recursive watch, until it fails once.
    async fn sync_tree(
        &self,
        state: &mut State,
        resource: &ProjectDemand,
    ) -> Result<Option<ScopeState>, ServiceError> {
        if state.tree_unavailable {
            return Ok(None);
        }
        let spec = ScopeSpec {
            id: project_scope(&resource.project_id),
            kind: ScopeKind::Tree {
                root: resource.root.clone(),
            },
            paths: Vec::new(),
            poll_interval: PROJECT_POLL,
        };
        match self.source(state)?.sync(spec).await {
            Ok(synced) => Ok(Some(synced)),
            Err(error) => {
                state.tree_unavailable = true;
                tracing::warn!(
                    %error,
                    "Recursive project watching unavailable; using per-directory watches"
                );
                Ok(None)
            }
        }
    }

    async fn rebuild_repositories(
        &self,
        state: &mut State,
    ) -> Result<HashMap<String, ScopeState>, ServiceError> {
        let mut union: Vec<RepositoryDemand> = Vec::new();
        for demand in state
            .repositories_by_owner
            .iter()
            .flat_map(|(_, owned)| owned)
        {
            if !union.iter().any(|r| r.is(&demand.project_id, &demand.repo)) {
                union.push(demand.clone());
            }
        }
        let previous = std::mem::replace(&mut state.repositories, union.clone());
        for gone in previous
            .iter()
            .filter(|old| !union.iter().any(|r| r.is(&old.project_id, &old.repo)))
        {
            let source = self.source(state)?;
            source
                .remove(repository_scope(&gone.project_id, &gone.repo))
                .await
                .map_err(failed)?;
        }
        let mut states = HashMap::new();
        for resource in union {
            let id = repository_scope(&resource.project_id, &resource.repo);
            let synced = self
                .source(state)?
                .sync(ScopeSpec {
                    id: id.clone(),
                    kind: ScopeKind::Git {
                        repository: resource.directory,
                    },
                    paths: Vec::new(),
                    poll_interval: REPOSITORY_POLL,
                })
                .await
                .map_err(failed)?;
            states.insert(id, synced);
        }
        Ok(states)
    }

    async fn on_notice(&self, change: ChangeNotice) {
        let state = self.inner.state.lock().await;
        let project = state
            .projects
            .iter()
            .find(|p| project_scope(&p.project_id) == change.scope_id)
            .map(|p| {
                let healthy = state.healthy_trees.contains(&p.project_id);
                (p.project_id.clone(), p.root.clone(), healthy)
            });
        let repository = state
            .repositories
            .iter()
            .find(|r| repository_scope(&r.project_id, &r.repo) == change.scope_id)
            .cloned();
        drop(state);
        let observer = &self.inner.observer;
        if let Some((project_id, root, healthy_tree)) = project {
            let uncertain = is_uncertain_poll(ScopeClass::Directory, &change.causes);
            let directories = if change.full_refresh_required {
                Vec::new()
            } else {
                notice::changed_directories(&root, &change.paths)
            };
            // The poll of a healthy recursive watch proves nothing changed.
            if !(uncertain && healthy_tree) {
                let changed = (!change.full_refresh_required)
                    .then(|| notice::project_relative_paths(&root, &change.paths));
                if changed.as_ref().is_none_or(|paths| !paths.is_empty()) {
                    observer.project_paths_changed(&project_id, changed.as_deref());
                }
            }
            observer.project_notice(&project_id, uncertain);
            let mut data = json!({
                "projectId": project_id,
                "generation": change.generation,
                "directories": directories,
                "fullRefreshRequired": change.full_refresh_required,
            });
            if uncertain {
                data["refreshCause"] = "uncertain_poll".into();
            }
            self.inner
                .notices
                .publish("filesystem.project.changed", data);
            return;
        }
        let Some(repository) = repository else {
            return;
        };
        let uncertain = is_uncertain_poll(ScopeClass::Git, &change.causes);
        let branches = remote_ref_branches(&change.paths);
        if branches.is_some() || (change.full_refresh_required && !uncertain) {
            observer.remote_refs_changed(
                &repository.project_id,
                &repository.repo,
                &branches.unwrap_or_default(),
            );
        }
        observer.repository_changed(&repository.directory, uncertain);
        observer.repository_notice(
            &repository.project_id,
            &repository.repo,
            uncertain,
            touches_worktree_entries(&change.paths),
        );
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
