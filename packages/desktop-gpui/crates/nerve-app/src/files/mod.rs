//! The shared files model: a per-project directory cache with paged loading,
//! live updates from the daemon's file monitor, per-file git status and the
//! file operations. Panels read it and call its methods; it has no UI.
//!
//! The pure parts (cache state transitions, refresh coalescing, monitor
//! demand, git decoration rules) are GPUI-free and unit-tested:
//! [`cache`], [`refresh`], [`monitor`], [`git_status`], [`paths`]. This
//! module drives them with the workbench channel. Ports of the web's
//! `file-explorer-actions.svelte.ts`, `file-panel-controller.svelte.ts` and
//! `files-tree-controller.svelte.ts`.

pub mod autosave;
pub mod cache;
pub mod changes;
pub mod compare;
pub mod daemon_io;
pub mod document;
pub mod drafts;
pub mod editor_prefs;
pub mod git_status;
pub mod guard;
mod import;
pub mod kind;
pub mod local;
pub mod monitor;
pub mod open;
pub mod pane;
pub mod paths;
#[allow(dead_code)] // Hosted by the file tab.
pub mod previews;
pub mod refresh;

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;
use std::path::PathBuf;

use futures::StreamExt;
use gpui::{AppContext, Context, Entity, EventEmitter, Task, WeakEntity};
use nerve_client::Client;
use nerve_client::contracts::operations::{
    FilesystemProjectEntriesCopy, FilesystemProjectEntriesCreate, FilesystemProjectEntriesDelete,
    FilesystemProjectEntriesList, FilesystemProjectEntriesMove, FilesystemProjectEntriesTrash,
    FilesystemProjectMonitorClear, FilesystemProjectMonitorSync, FilesystemProjectPathsSearch,
};
use nerve_client::contracts::{
    FilesystemProjectChangedNotice, FilesystemProjectEntriesCopyParams,
    FilesystemProjectEntriesCreateParams, FilesystemProjectEntriesCreateParamsKind,
    FilesystemProjectEntriesDeleteParams, FilesystemProjectEntriesListParams,
    FilesystemProjectEntriesMoveParams, FilesystemProjectEntriesTrashParams,
    FilesystemProjectMonitorClearParams, FilesystemProjectMonitorSyncParams,
    FilesystemProjectPathsSearchParams, FilesystemProjectPathsSearchParamsKindsItem,
};

use self::cache::{Entry, EntryKind, LoadKind, LoadRequest, Loaded, PAGE_SIZE, ProjectCache};
use self::git_status::{Decorations, FileStatus};
use self::monitor::{MAX_MONITORED_DIRECTORIES, MonitorJob, MonitorQueue};
pub use self::paths::FilePath;
use self::paths::parent_path;
use self::refresh::{Change, RefreshQueue, RefreshScope};
use crate::git::{GitEvent, GitWorkspace, read_files_status};
use crate::hub::{Hub, HubEvent};
use crate::project_index::ProjectIndex;

/// Folders reloaded at once by a refresh.
const REFRESH_CONCURRENCY: usize = 4;

/// What a panel can ask the model to create.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateKind {
    File,
    Directory,
}

/// How `delete` removes entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteMode {
    /// To the OS trash of the daemon's machine.
    Trash,
    /// Permanently (no menu item offers it yet).
    #[allow(dead_code)]
    Delete,
}

/// A `filesystem.project.paths.search` match.
#[allow(dead_code)] // the global filter (WP6)
#[derive(Clone, Debug, PartialEq)]
pub struct PathMatch {
    pub path: String,
    pub is_dir: bool,
    pub score: f64,
    /// Matched character indices into `path`, for highlighting.
    pub positions: Vec<usize>,
}

#[allow(dead_code)] // the global filter (WP6)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathSearch {
    pub matches: Vec<PathMatch>,
    /// The index was still building or hit its budget.
    pub incomplete: bool,
}

/// What the model tells panels beyond "something changed" (`cx.notify`).
pub enum FilesEvent {
    /// A file operation completed (the cache is already updated).
    Operation,
}

impl EventEmitter<FilesEvent> for FilesModel {}

struct ProjectFiles {
    cache: ProjectCache,
    queue: RefreshQueue,
    decorations: Decorations,
    git_issue: Option<String>,
    git_generation: u64,
    monitor_issue: Option<String>,
    /// Folders wanted by the last monitor demand, before the cap.
    monitor_requested: usize,
}

impl ProjectFiles {
    fn new() -> Self {
        Self {
            cache: ProjectCache::default(),
            queue: RefreshQueue::default(),
            decorations: Decorations::default(),
            git_issue: None,
            git_generation: 0,
            monitor_issue: None,
            monitor_requested: 0,
        }
    }
}

pub struct FilesModel {
    workbench: Client,
    hub: WeakEntity<Hub>,
    /// The selected project; what the methods act on.
    active: Option<String>,
    /// A panel shows the files: only then are folders monitored.
    visible: bool,
    projects: HashMap<String, ProjectFiles>,
    monitor: MonitorQueue,
}

impl FilesModel {
    /// Follows `hub` (selected project, workbench reconnects, notices) and
    /// `git` (status changes).
    pub fn new(
        hub: &Entity<Hub>,
        index: &Entity<ProjectIndex>,
        git: &Entity<GitWorkspace>,
        workbench: Client,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(index, |this, index, cx| {
            let project = index.read(cx).selected().map(str::to_string);
            this.follow(project, cx);
        })
        .detach();
        cx.subscribe(hub, |this, _, event, cx| match event {
            HubEvent::WorkbenchConnected => this.reconnected(cx),
            HubEvent::WorkbenchNotice { event_type, data }
                if event_type == "filesystem.project.changed" =>
            {
                this.changed(data, cx)
            }
            _ => {}
        })
        .detach();
        cx.subscribe(git, |this, _, event, cx| {
            let GitEvent::Changed { project_id } = event;
            if this.is_live(project_id) {
                this.refresh_git_status(project_id.clone(), cx);
            }
        })
        .detach();
        Self {
            workbench,
            hub: hub.downgrade(),
            active: None,
            visible: false,
            projects: HashMap::new(),
            monitor: MonitorQueue::default(),
        }
    }

    // ---------- reading ----------

    pub fn active_project(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// The active project's cache.
    pub fn cache(&self) -> Option<&ProjectCache> {
        Some(&self.projects.get(self.active.as_ref()?)?.cache)
    }

    /// The active project's git decorations by path.
    pub fn decorations(&self) -> Option<&Decorations> {
        Some(&self.projects.get(self.active.as_ref()?)?.decorations)
    }

    /// Why git decorations may be missing or outdated.
    pub fn git_issue(&self) -> Option<&str> {
        self.projects
            .get(self.active.as_ref()?)?
            .git_issue
            .as_deref()
    }

    /// Why live updates are off, degraded or partial (the panel posts it to
    /// the header notifications; the demand is re-sent as folders open).
    pub fn monitor_issue(&self) -> Option<&str> {
        self.projects
            .get(self.active.as_ref()?)?
            .monitor_issue
            .as_deref()
    }

    /// Whether a listing is loading or a refresh is queued or running.
    pub fn is_busy(&self) -> bool {
        self.active
            .as_ref()
            .and_then(|p| self.projects.get(p))
            .is_some_and(|p| p.queue.has_pending() || p.cache.directories().any(|d| d.is_busy()))
    }

    fn is_live(&self, project_id: &str) -> bool {
        self.visible && self.active.as_deref() == Some(project_id)
    }

    // ---------- lifecycle ----------

    /// A panel shows (or stops showing) the files. Only while shown are the
    /// root and expanded folders watched.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            self.activate(true, cx);
        } else if let Some(project_id) = self.active.clone() {
            self.monitor.demand(MonitorJob::Clear {
                project_id: project_id.clone(),
            });
            if let Some(project) = self.projects.get_mut(&project_id) {
                // The monitor starts over, and so does its generation.
                project.queue = RefreshQueue::default();
                project.monitor_issue = None;
            }
            self.pump_monitor(cx);
        }
    }

    fn follow(&mut self, project: Option<String>, cx: &mut Context<Self>) {
        if project == self.active {
            return;
        }
        let previous = std::mem::replace(&mut self.active, project);
        if self.visible
            && let Some(project_id) = previous
        {
            self.monitor.demand(MonitorJob::Clear { project_id });
            self.pump_monitor(cx);
        }
        self.activate(false, cx);
        cx.notify();
    }

    /// Loads the root, watches the folders and reads git status. With
    /// `reload`, folders already cached are refreshed too.
    fn activate(&mut self, reload: bool, cx: &mut Context<Self>) {
        let (true, Some(project_id)) = (self.visible, self.active.clone()) else {
            return;
        };
        let project = self
            .projects
            .entry(project_id.clone())
            .or_insert_with(ProjectFiles::new);
        if let Some(request) = project.cache.begin_root() {
            self.run_load(project_id.clone(), String::new(), request, cx);
        } else if reload {
            self.request_full_refresh(cx);
        }
        self.sync_monitor(cx);
        self.refresh_git_status(project_id, cx);
    }

    fn reconnected(&mut self, cx: &mut Context<Self>) {
        // Watches belong to the workbench session: declare them again, and
        // catch up on what happened meanwhile.
        if self.visible && self.active.is_some() {
            self.sync_monitor(cx);
            self.request_full_refresh(cx);
        }
    }

    // ---------- tree state ----------

    /// Expands a folder, loading it when needed.
    pub fn expand(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(project_id) = self.active.clone() else {
            return;
        };
        let project = self
            .projects
            .entry(project_id.clone())
            .or_insert_with(ProjectFiles::new);
        if let Some((path, request)) = project.cache.expand(path) {
            self.run_load(project_id, path, request, cx);
        }
        self.sync_monitor(cx);
        cx.notify();
    }

    pub fn collapse(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Some(project) = self.active_mut() {
            project.cache.collapse(path);
            self.sync_monitor(cx);
            cx.notify();
        }
    }

    pub fn collapse_all(&mut self, cx: &mut Context<Self>) {
        if let Some(project) = self.active_mut() {
            project.cache.collapse_all();
            self.sync_monitor(cx);
            cx.notify();
        }
    }

    /// Loads the next page of `path` (when the view nears the end of its
    /// listing). Does nothing without a next page or while loading.
    pub fn load_more(&mut self, path: &str, cx: &mut Context<Self>) {
        self.load(path, LoadKind::Append, cx);
    }

    /// Reloads `path` after a failed load.
    pub fn retry(&mut self, path: &str, cx: &mut Context<Self>) {
        self.load(path, LoadKind::Refresh, cx);
    }

    fn load(&mut self, path: &str, kind: LoadKind, cx: &mut Context<Self>) {
        let Some(project_id) = self.active.clone() else {
            return;
        };
        let Some(project) = self.projects.get_mut(&project_id) else {
            return;
        };
        let directory = project.cache.directory_mut(path);
        let kind = if kind == LoadKind::Refresh && directory.pages_loaded == 0 {
            LoadKind::First
        } else {
            kind
        };
        if let Some(request) = directory.begin(kind) {
            self.run_load(project_id, path.to_string(), request, cx);
        }
    }

    fn active_mut(&mut self) -> Option<&mut ProjectFiles> {
        self.projects.get_mut(self.active.as_ref()?)
    }

    // ---------- loading ----------

    fn run_load(
        &mut self,
        project_id: String,
        path: String,
        request: LoadRequest,
        cx: &mut Context<Self>,
    ) {
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = fetch_pages(&workbench, &project_id, &path, &request).await;
            let _ = this.update(cx, |this, cx| {
                this.finish_load(&project_id, &path, &request, result, cx)
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_load(
        &mut self,
        project_id: &str,
        path: &str,
        request: &LoadRequest,
        result: Result<Loaded, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.projects.get_mut(project_id) else {
            return;
        };
        let directory = project.cache.directory_mut(path);
        let applied = match result {
            Ok(loaded) => directory.finish(request, loaded),
            Err(message) => directory.fail(request, message),
        };
        if applied {
            cx.notify();
        }
    }

    // ---------- live updates ----------

    fn changed(&mut self, data: &serde_json::Value, cx: &mut Context<Self>) {
        let Ok(notice) = serde_json::from_value::<FilesystemProjectChangedNotice>(data.clone())
        else {
            return;
        };
        if !self.is_live(&notice.project_id) {
            return;
        }
        let Some(project) = self.projects.get_mut(&notice.project_id) else {
            return;
        };
        project.cache.mark_unmonitored_stale(&notice.directories);
        project.queue.accept(Change {
            generation: notice.generation,
            directories: notice.directories,
            full_refresh_required: notice.full_refresh_required,
        });
        self.pump_refresh(notice.project_id, cx);
    }

    /// Reloads every watched, cached folder and the git status (the Refresh
    /// button).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.request_full_refresh(cx);
        if let Some(project_id) = self.active.clone() {
            self.refresh_git_status(project_id, cx);
        }
    }

    fn request_full_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(project_id) = self.active.clone() else {
            return;
        };
        if let Some(project) = self.projects.get_mut(&project_id) {
            project.queue.request_full();
            self.pump_refresh(project_id, cx);
        }
    }

    /// Reloads `directories` (after a file operation changed them) and marks
    /// the unwatched ones stale.
    fn refresh_directories(
        &mut self,
        project_id: &str,
        directories: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(project) = self.projects.get_mut(project_id) {
            project.cache.mark_unmonitored_stale(&directories);
            project.queue.request_directories(directories);
            self.pump_refresh(project_id.to_string(), cx);
            self.refresh_git_status(project_id.to_string(), cx);
        }
    }

    fn pump_refresh(&mut self, project_id: String, cx: &mut Context<Self>) {
        let Some(project) = self.projects.get_mut(&project_id) else {
            return;
        };
        let Some(scope) = project.queue.take() else {
            return;
        };
        let wanted = match &scope {
            RefreshScope::Full => None,
            RefreshScope::Directories(list) => Some(list.as_slice()),
        };
        let mut jobs = Vec::new();
        for path in project.cache.refresh_targets(wanted) {
            if let Some(request) = project.cache.directory_mut(&path).begin(LoadKind::Refresh) {
                jobs.push((path, request));
            }
        }
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let fetch_project = project_id.clone();
            let mut results = futures::stream::iter(jobs.into_iter().map(|(path, request)| {
                let workbench = workbench.clone();
                let project_id = fetch_project.clone();
                async move {
                    let result = fetch_pages(&workbench, &project_id, &path, &request).await;
                    (path, request, result)
                }
            }))
            .buffer_unordered(REFRESH_CONCURRENCY);
            while let Some((path, request, result)) = results.next().await {
                let applied = this.update(cx, |this, cx| {
                    this.finish_load(&project_id, &path, &request, result, cx)
                });
                if applied.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(project) = this.projects.get_mut(&project_id) {
                    project.queue.finish();
                }
                this.pump_refresh(project_id, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ---------- monitor ----------

    /// Declares the root and expanded folders to the daemon's monitor.
    pub fn sync_monitor(&mut self, cx: &mut Context<Self>) {
        let (true, Some(project_id)) = (self.visible, self.active.clone()) else {
            return;
        };
        let Some(project) = self.projects.get_mut(&project_id) else {
            return;
        };
        let limited = monitor::limit_monitored_directories(
            &project.cache.monitored_directories(),
            MAX_MONITORED_DIRECTORIES,
        );
        project.monitor_requested = limited.requested;
        self.monitor.demand(MonitorJob::Sync {
            project_id,
            directories: limited.directories,
        });
        self.pump_monitor(cx);
    }

    fn pump_monitor(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.monitor.take() else {
            return;
        };
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = match &job {
                MonitorJob::Sync {
                    project_id,
                    directories,
                } => workbench
                    .request::<FilesystemProjectMonitorSync>(&FilesystemProjectMonitorSyncParams {
                        project_id: project_id.clone(),
                        directories: directories.clone(),
                    })
                    .await
                    .map(|state| Some((state.active, state.degraded))),
                MonitorJob::Clear { project_id } => workbench
                    .request::<FilesystemProjectMonitorClear>(
                        &FilesystemProjectMonitorClearParams {
                            project_id: project_id.clone(),
                        },
                    )
                    .await
                    .map(|_| None),
            };
            let _ = this.update(cx, |this, cx| {
                this.monitor.finish();
                this.finish_monitor(&job, result.map_err(|e| e.to_string()), cx);
                this.pump_monitor(cx);
            });
        })
        .detach();
    }

    fn finish_monitor(
        &mut self,
        job: &MonitorJob,
        result: Result<Option<(bool, bool)>, String>,
        cx: &mut Context<Self>,
    ) {
        let MonitorJob::Sync {
            project_id,
            directories,
        } = job
        else {
            return;
        };
        // A newer demand (or a hidden panel) makes this reply moot.
        if !self.is_live(project_id) || self.monitor.has_pending(project_id) {
            return;
        }
        let Some(project) = self.projects.get_mut(project_id) else {
            return;
        };
        project.monitor_issue = match result {
            Ok(Some((active, degraded))) => monitor::describe_monitor_state(
                active,
                degraded,
                project.monitor_requested,
                directories.len(),
            ),
            Ok(None) => None,
            Err(e) => Some(monitor::describe_monitor_failure(&e)),
        };
        cx.notify();
    }

    // ---------- git status ----------

    /// Reads per-file git status for the decorations. A read that crossed a
    /// monitor poll (`stale`) is repeated once.
    pub fn refresh_git_status(&mut self, project_id: String, cx: &mut Context<Self>) {
        let Some(project) = self.projects.get_mut(&project_id) else {
            return;
        };
        project.git_generation += 1;
        let generation = project.git_generation;
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            for attempt in 0..2 {
                let Some(result) = read_files_status(&workbench, &project_id, false).await else {
                    break;
                };
                let stale = result.as_ref().is_ok_and(|r| r.stale == Some(true));
                let applied = this.update(cx, |this, cx| {
                    this.apply_git_status(&project_id, generation, result, cx)
                });
                if !matches!(applied, Ok(true)) || !stale || attempt > 0 {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_git_status(
        &mut self,
        project_id: &str,
        generation: u64,
        result: Result<
            nerve_client::contracts::GitProjectFilesStatusGetResult,
            nerve_client::ClientError,
        >,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(project) = self.projects.get_mut(project_id) else {
            return false;
        };
        if project.git_generation != generation {
            return false;
        }
        match result {
            Ok(response) => {
                let files: Vec<FileStatus> = response
                    .files
                    .iter()
                    .map(|f| FileStatus {
                        path: f.path.clone(),
                        index: f.index.chars().next().unwrap_or(' '),
                        worktree: f.worktree.chars().next().unwrap_or(' '),
                        untracked: f.untracked,
                    })
                    .collect();
                project.decorations = Decorations::index(&files);
                // Repositories that cannot be read are reported by the
                // daemon (bell notices); only a failed request is ours.
                project.git_issue = None;
            }
            // Decorations are best effort: keep the last status.
            Err(e) => project.git_issue = Some(git_status::describe_status_failure(&e.to_string())),
        }
        cx.notify();
        true
    }

    // ---------- operations ----------

    fn require_project(&self) -> Result<String, String> {
        self.active
            .clone()
            .ok_or_else(|| "No project is selected.".to_string())
    }

    /// Creates a file or folder named `name` in `parent` (`""` is the root).
    pub fn create(
        &mut self,
        parent: &str,
        name: &str,
        kind: CreateKind,
        cx: &mut Context<Self>,
    ) -> Task<Result<Entry, String>> {
        let project_id = match self.require_project() {
            Ok(p) => p,
            Err(e) => return Task::ready(Err(e)),
        };
        let workbench = self.workbench.clone();
        let parent = parent.to_string();
        let params = FilesystemProjectEntriesCreateParams {
            kind: match kind {
                CreateKind::File => FilesystemProjectEntriesCreateParamsKind::File,
                CreateKind::Directory => FilesystemProjectEntriesCreateParamsKind::Directory,
            },
            name: name.to_string(),
            parent_path: (!parent.is_empty()).then(|| parent.clone()),
            project_id: project_id.clone(),
        };
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<FilesystemProjectEntriesCreate>(&params)
                .await;
            let entry = Entry::from(result.map_err(|e| e.to_string())?.entry);
            let _ = this.update(cx, |this, cx| this.operated(&project_id, vec![parent], cx));
            Ok(entry)
        })
    }

    /// Reads folders of `project_id` afresh and completely, leaving the cache
    /// alone. Folders that no longer exist are missing from the result.
    pub fn read_directories(
        &self,
        project_id: &str,
        directories: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Task<Result<HashMap<String, Vec<Entry>>, String>> {
        let workbench = self.workbench.clone();
        let project_id = project_id.to_string();
        cx.background_spawn(async move {
            let mut request = LoadRequest {
                kind: LoadKind::First,
                generation: 0,
                cursor: None,
                pages: u32::MAX,
            };
            let mut out = HashMap::new();
            let mut failed = false;
            for path in directories {
                match fetch_pages(&workbench, &project_id, &path, &request).await {
                    Ok(loaded) => {
                        out.insert(path, loaded.entries);
                    }
                    Err(_) => failed = true,
                }
            }
            // The daemon does not say why a listing failed. When the root
            // still lists, the folder is gone; else nothing can be read.
            if failed {
                request.pages = 1;
                fetch_pages(&workbench, &project_id, "", &request).await?;
            }
            Ok(out)
        })
    }

    /// Renames or moves `from` to `to` (fails when `to` exists). Like
    /// [`Self::copy_entry`] and [`Self::delete`] it names its project, so a
    /// sequence stays in it when another one is selected meanwhile.
    pub fn move_entry(
        &mut self,
        project_id: &str,
        from: &str,
        to: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<Entry, String>> {
        let project_id = project_id.to_string();
        let workbench = self.workbench.clone();
        let (from, to) = (from.to_string(), to.to_string());
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<FilesystemProjectEntriesMove>(&FilesystemProjectEntriesMoveParams {
                    from: from.clone(),
                    to: to.clone(),
                    project_id: project_id.clone(),
                })
                .await;
            let entry = Entry::from(result.map_err(|e| e.to_string())?.entry);
            let _ = this.update(cx, |this, cx| {
                if let Some(project) = this.projects.get_mut(&project_id) {
                    project.cache.retarget(&from, &to);
                }
                let parents = vec![parent_path(&from).to_string(), parent_path(&to).to_string()];
                this.operated(&project_id, parents, cx);
            });
            Ok(entry)
        })
    }

    /// Copies `from` (recursively) to `to` (fails when `to` exists).
    pub fn copy_entry(
        &mut self,
        project_id: &str,
        from: &str,
        to: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<Entry, String>> {
        let project_id = project_id.to_string();
        let workbench = self.workbench.clone();
        let (from, to) = (from.to_string(), to.to_string());
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<FilesystemProjectEntriesCopy>(&FilesystemProjectEntriesCopyParams {
                    from,
                    to: to.clone(),
                    project_id: project_id.clone(),
                })
                .await;
            let entry = Entry::from(result.map_err(|e| e.to_string())?.entry);
            let _ = this.update(cx, |this, cx| {
                this.operated(&project_id, vec![parent_path(&to).to_string()], cx)
            });
            Ok(entry)
        })
    }

    /// Removes `paths`, to the OS trash or permanently. Returns the paths
    /// removed.
    pub fn delete(
        &mut self,
        project_id: &str,
        paths: Vec<String>,
        mode: DeleteMode,
        cx: &mut Context<Self>,
    ) -> Task<Result<Vec<String>, String>> {
        let project_id = project_id.to_string();
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let deleted = match mode {
                DeleteMode::Delete => {
                    workbench
                        .request::<FilesystemProjectEntriesDelete>(
                            &FilesystemProjectEntriesDeleteParams {
                                paths: paths.clone(),
                                project_id: project_id.clone(),
                            },
                        )
                        .await
                        .map_err(|e| e.to_string())?
                        .deleted
                }
                DeleteMode::Trash => {
                    workbench
                        .request::<FilesystemProjectEntriesTrash>(
                            &FilesystemProjectEntriesTrashParams {
                                paths: paths.clone(),
                                project_id: project_id.clone(),
                            },
                        )
                        .await
                        .map_err(|e| e.to_string())?
                        .deleted
                }
            };
            let _ = this.update(cx, |this, cx| {
                let mut parents = Vec::new();
                if let Some(project) = this.projects.get_mut(&project_id) {
                    for path in &deleted {
                        project.cache.discard(path);
                        parents.push(parent_path(path).to_string());
                    }
                }
                this.operated(&project_id, parents, cx);
            });
            Ok(deleted)
        })
    }

    /// Uploads files and folders from this machine into the folder `target`
    /// (`""` is the root) through the daemon, keeping their structure; a name
    /// already taken there fails the upload. Returns the new project-relative
    /// paths.
    pub fn import(
        &mut self,
        target: &str,
        sources: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Task<Result<Vec<String>, String>> {
        let project_id = match self.require_project() {
            Ok(p) => p,
            Err(e) => return Task::ready(Err(e)),
        };
        let Some(daemon) = self.hub.upgrade().map(|s| s.read(cx).daemon.clone()) else {
            return Task::ready(Err("The app is shutting down.".to_string()));
        };
        let workbench = self.workbench.clone();
        let target = target.to_string();
        cx.spawn(async move |this, cx| {
            // The cached listing may be stale or partial: read the folder's
            // names fresh so collisions are renamed against what exists now.
            let everything = LoadRequest {
                kind: LoadKind::First,
                generation: 0,
                cursor: None,
                pages: u32::MAX,
            };
            let taken: HashSet<String> =
                match fetch_pages(&workbench, &project_id, &target, &everything).await {
                    Ok(loaded) => loaded.entries.into_iter().map(|e| e.name).collect(),
                    Err(e) => return Err(format!("Could not read the destination folder: {e}")),
                };
            let directory = target.clone();
            let project = project_id.clone();
            let result = cx
                .background_spawn(async move {
                    import::import(&daemon, &project, &directory, &sources, &taken).await
                })
                .await;
            // Even a failed upload may have created folders on the daemon.
            let _ = this.update(cx, |this, cx| {
                this.operated(&project_id, vec![target.clone()], cx)
            });
            result
        })
    }

    #[allow(dead_code)] // the global filter (WP6)
    /// Fuzzy path search over the project (quick open and the files filter).
    /// Reads only; the cache is untouched.
    pub fn search_paths(
        &self,
        query: &str,
        limit: u64,
        kinds: &[CreateKind],
        cx: &mut Context<Self>,
    ) -> Task<Result<PathSearch, String>> {
        let project_id = match self.require_project() {
            Ok(p) => p,
            Err(e) => return Task::ready(Err(e)),
        };
        let workbench = self.workbench.clone();
        let params = FilesystemProjectPathsSearchParams {
            kinds: kinds
                .iter()
                .map(|k| match k {
                    CreateKind::File => FilesystemProjectPathsSearchParamsKindsItem::File,
                    CreateKind::Directory => FilesystemProjectPathsSearchParamsKindsItem::Directory,
                })
                .collect(),
            limit: NonZeroU64::new(limit),
            project_id,
            query: query.to_string(),
        };
        cx.background_spawn(async move {
            let result = workbench
                .request::<FilesystemProjectPathsSearch>(&params)
                .await
                .map_err(|e| e.to_string())?;
            Ok(PathSearch {
                incomplete: result.incomplete,
                matches: result
                    .matches
                    .into_iter()
                    .map(|m| PathMatch {
                        is_dir: format!("{:?}", m.kind) == "Directory",
                        path: m.path,
                        score: m.score,
                        positions: m.positions.into_iter().map(|p| p as usize).collect(),
                    })
                    .collect(),
            })
        })
    }

    /// After an operation: reload the folders it touched.
    fn operated(&mut self, project_id: &str, mut parents: Vec<String>, cx: &mut Context<Self>) {
        parents.dedup();
        self.refresh_directories(project_id, parents, cx);
        self.sync_monitor(cx);
        cx.emit(FilesEvent::Operation);
        cx.notify();
    }
}

/// Fetches `request.pages` pages of `path`, starting at its cursor.
async fn fetch_pages(
    workbench: &Client,
    project_id: &str,
    path: &str,
    request: &LoadRequest,
) -> Result<Loaded, String> {
    let mut entries = Vec::new();
    let mut cursor = request.cursor.clone();
    let mut pages = 0;
    loop {
        let result = workbench
            .request::<FilesystemProjectEntriesList>(&FilesystemProjectEntriesListParams {
                cursor: cursor.clone(),
                limit: NonZeroU64::new(PAGE_SIZE),
                path: (!path.is_empty()).then(|| path.to_string()),
                project_id: project_id.to_string(),
            })
            .await
            .map_err(|e| e.to_string())?;
        entries.extend(result.entries.into_iter().map(Entry::from));
        cursor = result.next_cursor;
        pages += 1;
        if cursor.is_none() || pages >= request.pages {
            break;
        }
    }
    Ok(Loaded {
        entries,
        next_cursor: cursor,
        pages,
    })
}

macro_rules! entry_from {
    ($item:ty, $kind:ident) => {
        impl From<$item> for Entry {
            fn from(item: $item) -> Self {
                use nerve_client::contracts::$kind as K;
                Entry {
                    path: item.path,
                    name: item.name,
                    kind: match item.kind {
                        K::File => EntryKind::File,
                        K::Directory => EntryKind::Directory,
                        K::Other => EntryKind::Other,
                    },
                    symlink: item.symlink,
                    ignored: item.ignored,
                }
            }
        }
    };
}

entry_from!(
    nerve_client::contracts::FilesystemProjectEntriesListResultEntriesItem,
    FilesystemProjectEntriesListResultEntriesItemKind
);
entry_from!(
    nerve_client::contracts::FilesystemProjectEntriesCreateResultEntry,
    FilesystemProjectEntriesCreateResultEntryKind
);
entry_from!(
    nerve_client::contracts::FilesystemProjectEntriesMoveResultEntry,
    FilesystemProjectEntriesMoveResultEntryKind
);
