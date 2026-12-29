//! The shared issue model: each GitHub repository's open issues
//! (`github.issue.snapshot.get`), the watch the daemon is asked to keep while
//! they are on screen, refreshes on `github.issue.changed`, the remembered
//! panel preferences and GitHub's search beyond a cut-off list. The Issues
//! panel and the issue tabs read it. The counterpart of
//! [`PrModel`](super::PrModel), without operations: agents change issues.

pub mod filters;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use gpui::{Context, Entity, EventEmitter, Task};
use nerve_client::Client;
use nerve_client::contracts::operations::{
    GithubIssueRefresh, GithubIssueSearch, GithubIssueSnapshotGet, GithubIssueWatchClear,
    GithubIssueWatchSync,
};
use nerve_client::contracts::{
    GithubIssue, GithubIssueChangedNotice, GithubIssueSearchParams, GithubIssueSnapshot,
    GithubIssueSnapshotGetParams,
};

use self::filters::{Overview, Preferences, Source, overview};
use super::filters::{Checkout, CheckoutGroup, group_checkouts, repository_key};
use super::message;
use super::watch::accepts;
use crate::git::GitWorkspace;
use crate::hub::{Hub, HubEvent};
use crate::local_storage::LocalStorage;
use crate::open_tabs::OpenTabs;
use crate::project_index::ProjectIndex;

/// What the issue tabs react to.
pub enum IssueEvent {
    /// These issues of `repo` changed, or left the open ones.
    Changed { repo: String, numbers: Vec<u64> },
}

impl EventEmitter<IssueEvent> for IssueModel {}

/// How long changes of what is on screen are batched.
const DELIVERY_DELAY: Duration = Duration::from_millis(80);
/// How long typing pauses before GitHub is searched.
const SEARCH_DELAY: Duration = Duration::from_millis(400);

#[derive(Default)]
struct RepoState {
    snapshot: Option<GithubIssueSnapshot>,
    refreshing: bool,
    error: Option<String>,
    /// The daemon restarted: its revisions start over.
    reset_revision: bool,
}

/// A project and one of its repositories.
type Watched = (String, String);

pub struct IssueModel {
    workbench: Client,
    git: Entity<GitWorkspace>,
    project: Option<String>,
    groups: Vec<CheckoutGroup>,
    repos: HashMap<String, RepoState>,
    panel_visible: bool,
    /// Repositories of the project's issue tabs.
    tabs: BTreeSet<String>,
    sent: BTreeSet<Watched>,
    dirty: bool,
    delivery: Option<Task<()>>,
    preferences: HashMap<String, Preferences>,
    query: String,
    /// By repository, for `query`.
    found: HashMap<String, Vec<GithubIssue>>,
    searching: Option<Task<()>>,
}

fn preferences_key(project: &str) -> String {
    format!("git.issuePanel.v1:{project}")
}

impl IssueModel {
    /// Follows `hub`: its selected project and issue tabs, workbench
    /// (re)connects and notices; and the git workspace's repositories.
    pub fn new(
        hub: &Entity<Hub>,
        (index, open): (&Entity<ProjectIndex>, &Entity<OpenTabs>),
        git: &Entity<GitWorkspace>,
        workbench: Client,
        cx: &mut Context<Self>,
    ) -> Self {
        let follow = {
            let (index, open) = (index.clone(), open.clone());
            move |this: &mut Self, cx: &mut Context<Self>| {
                let project = index.read(cx).selected().map(str::to_string);
                let tabs = open.read(cx).tabs().issues();
                this.follow(
                    project,
                    tabs.into_iter().map(|(repo, _)| repo).collect(),
                    cx,
                );
            }
        };
        let on_tabs = follow.clone();
        cx.observe(index, move |this, _, cx| follow(this, cx))
            .detach();
        cx.observe(open, move |this, _, cx| on_tabs(this, cx))
            .detach();
        cx.observe(git, |this, _, cx| this.regroup(cx)).detach();
        cx.subscribe(hub, |this, _, event, cx| match event {
            HubEvent::WorkbenchConnected => {
                // A restarted daemon owns a new revision sequence and no watches.
                for state in this.repos.values_mut() {
                    state.reset_revision = true;
                }
                this.sent.clear();
                this.schedule(cx);
            }
            HubEvent::WorkbenchNotice { event_type, data }
                if event_type == "github.issue.changed" =>
            {
                this.changed(data, cx)
            }
            _ => {}
        })
        .detach();
        Self {
            workbench,
            git: git.clone(),
            project: None,
            groups: Vec::new(),
            repos: HashMap::new(),
            panel_visible: false,
            tabs: BTreeSet::new(),
            sent: BTreeSet::new(),
            dirty: false,
            delivery: None,
            preferences: HashMap::new(),
            query: String::new(),
            found: HashMap::new(),
            searching: None,
        }
    }

    // ---------- reading ----------

    pub fn issue(&self, repo: &str, number: u64) -> Option<&GithubIssue> {
        let snapshot = self.repos.get(repo).and_then(|r| r.snapshot.as_ref());
        let listed = snapshot.map_or(&[][..], |s| s.issues.as_slice());
        let found = self.found.get(repo).map_or(&[][..], Vec::as_slice);
        let mut known = listed.iter().chain(found);
        known.find(|issue| issue.number == number)
    }

    /// The path in the project of the GitHub repository that `url` belongs to.
    pub fn repository_of(&self, url: &str) -> Option<&str> {
        let (key, _) = repository_key(Some(url))?;
        let group = self.groups.iter().find(|group| group.key == key)?;
        Some(&group.repository)
    }

    /// The project has a GitHub repository.
    pub fn has_repositories(&self) -> bool {
        !self.groups.is_empty()
    }

    pub fn is_refreshing(&self) -> bool {
        self.repos.values().any(|state| state.refreshing)
    }

    /// The panel's list. Repositories without issues are left out.
    pub fn overview(&mut self, cx: &gpui::App) -> Overview {
        let preferences = self.preferences(cx);
        let none = RepoState::default();
        let sources: Vec<Source> = self
            .groups
            .iter()
            .map(|group| {
                let state = self.repos.get(&group.repository).unwrap_or(&none);
                Source {
                    group,
                    snapshot: state.snapshot.as_ref(),
                    found: self
                        .found
                        .get(&group.repository)
                        .map_or(&[][..], Vec::as_slice),
                    error: state.error.as_deref(),
                }
            })
            .filter(|source| !source.snapshot.is_some_and(|s| s.disabled))
            .collect();
        if sources.is_empty() {
            // Every repository has issues switched off.
            return Overview {
                status: super::overview::Status::Ready,
                ..overview(&[], &preferences, "")
            };
        }
        overview(&sources, &preferences, &self.query)
    }

    // ---------- preferences and search ----------

    pub fn preferences(&mut self, cx: &gpui::App) -> Preferences {
        let Some(project) = &self.project else {
            return Preferences::default();
        };
        self.preferences
            .entry(project.clone())
            .or_insert_with(|| {
                LocalStorage::get::<Preferences>(cx, &preferences_key(project)).unwrap_or_default()
            })
            .clone()
    }

    pub fn set_preferences(&mut self, preferences: Preferences, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        LocalStorage::set(cx, &preferences_key(&project), &preferences);
        self.preferences.insert(project, preferences);
        cx.notify();
    }

    /// Searches the lists; for those that are cut off, GitHub as well.
    pub fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim();
        if self.query == query {
            return;
        }
        self.query = query.to_string();
        self.found.clear();
        self.searching = None;
        cx.notify();
        let Some(project) = self.project.clone().filter(|_| !query.is_empty()) else {
            return;
        };
        let cut_off = |repo: &String| {
            let snapshot = self.repos.get(repo).and_then(|r| r.snapshot.as_ref());
            snapshot.is_some_and(|s| s.truncated)
        };
        let repos: Vec<String> = self
            .groups
            .iter()
            .map(|group| group.repository.clone())
            .filter(cut_off)
            .collect();
        let text: String = query.chars().take(200).collect();
        let workbench = self.workbench.clone();
        // Dropped by the next keystroke, with the answers still to come.
        self.searching = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DELAY).await;
            for repo in repos {
                let params = GithubIssueSearchParams {
                    project_id: project.clone(),
                    repo: repo.clone(),
                    text: text.clone(),
                };
                match workbench.request::<GithubIssueSearch>(&params).await {
                    Ok(found) => {
                        let _ = this.update(cx, |this, cx| {
                            this.found.insert(repo, found.issues);
                            cx.notify();
                        });
                    }
                    Err(e) => tracing::debug!("github.issue.search: {e}"),
                }
            }
        }));
    }

    // ---------- demand ----------

    /// The issue list is on screen.
    pub fn set_panel_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.panel_visible != visible {
            self.panel_visible = visible;
            self.schedule(cx);
        }
    }

    fn follow(&mut self, project: Option<String>, tabs: BTreeSet<String>, cx: &mut Context<Self>) {
        let moved = project != self.project;
        if moved {
            self.project = project;
            self.repos.clear();
            self.found.clear();
            self.searching = None;
            self.groups.clear();
        }
        let tabs_changed = tabs != self.tabs;
        self.tabs = tabs;
        if moved {
            self.regroup(cx);
        } else if tabs_changed {
            self.schedule(cx);
        }
    }

    /// The git snapshot or a repository's remote changed.
    fn regroup(&mut self, cx: &mut Context<Self>) {
        let git = self.git.read(cx);
        let snapshot = git
            .snapshot()
            .filter(|git| Some(&git.project_id) == self.project.as_ref());
        let checkouts: Vec<Checkout> = snapshot
            .iter()
            .flat_map(|git| &git.summaries)
            .filter(|repo| repo.has_github_remote)
            .map(|repo| {
                let known = self.repos.get(&repo.relative_path);
                Checkout {
                    relative_path: repo.relative_path.clone(),
                    name: repo.name.clone(),
                    current_branch: None,
                    repository_url: known.and_then(|r| r.snapshot.as_ref()?.repository_url.clone()),
                }
            })
            .collect();
        let groups = group_checkouts(&checkouts);
        if groups != self.groups {
            self.groups = groups;
            self.schedule(cx);
            cx.notify();
        }
    }

    fn wanted(&self) -> BTreeSet<Watched> {
        let Some(project) = &self.project else {
            return BTreeSet::new();
        };
        let listed = self.groups.iter().filter(|_| self.panel_visible);
        listed
            .map(|group| &group.repository)
            .chain(&self.tabs)
            .map(|repo| (project.clone(), repo.clone()))
            .collect()
    }

    /// Tells the daemon what is on screen, one round at a time so that a clear
    /// never overtakes a watch.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        if self.delivery.is_some() {
            return;
        }
        self.delivery = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELIVERY_DELAY).await;
            loop {
                let round = this.update(cx, |this, _| {
                    if !std::mem::take(&mut this.dirty) {
                        this.delivery = None;
                        return None;
                    }
                    let wanted = this.wanted();
                    let clear: Vec<Watched> = this.sent.difference(&wanted).cloned().collect();
                    let watch: Vec<Watched> = wanted.difference(&this.sent).cloned().collect();
                    // At once, so that a reconnect meanwhile forgets them too.
                    this.sent = wanted;
                    Some((clear, watch, this.workbench.clone()))
                });
                let Ok(Some((clear, watch, workbench))) = round else {
                    return;
                };
                for (project, repo) in clear {
                    let params = params(&project, &repo);
                    if let Err(e) = workbench.request::<GithubIssueWatchClear>(&params).await {
                        tracing::debug!("github.issue.watch.clear: {e}");
                    }
                }
                for key in watch {
                    let params = params(&key.0, &key.1);
                    let watched = workbench.request::<GithubIssueWatchSync>(&params).await;
                    let read = match watched {
                        Ok(_) => workbench.request::<GithubIssueSnapshotGet>(&params).await,
                        Err(e) => Err(e),
                    };
                    let _ = this.update(cx, |this, cx| {
                        if read.is_err() {
                            this.sent.remove(&key);
                        }
                        this.ingest(&key.0, &key.1, read, cx);
                    });
                }
            }
        }));
    }

    // ---------- snapshots ----------

    fn ingest(
        &mut self,
        project: &str,
        repo: &str,
        read: Result<GithubIssueSnapshot, nerve_client::ClientError>,
        cx: &mut Context<Self>,
    ) {
        if self.project.as_deref() != Some(project) {
            return;
        }
        let state = self.repos.entry(repo.to_string()).or_default();
        state.refreshing = false;
        match read {
            Ok(snapshot) => {
                let held = state.snapshot.as_ref().filter(|_| !state.reset_revision);
                if accepts(held.map(|s| s.revision), snapshot.revision) {
                    state.snapshot = Some(snapshot);
                    state.reset_revision = false;
                }
                state.error = None;
            }
            Err(e) => {
                tracing::debug!("github.issue.snapshot.get: {e}");
                state.error = Some(message(&e));
            }
        }
        self.regroup(cx);
        cx.notify();
    }

    /// Reads `repo` from GitHub now.
    pub fn refresh(&mut self, repo: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        self.repos.entry(repo.to_string()).or_default().refreshing = true;
        cx.notify();
        let (workbench, repo) = (self.workbench.clone(), repo.to_string());
        cx.spawn(async move |this, cx| {
            let params = params(&project, &repo);
            let read = workbench.request::<GithubIssueRefresh>(&params).await;
            let _ = this.update(cx, |this, cx| this.ingest(&project, &repo, read, cx));
        })
        .detach();
    }

    pub fn refresh_all(&mut self, cx: &mut Context<Self>) {
        let repos: HashSet<String> = self.groups.iter().map(|g| g.repository.clone()).collect();
        for repo in repos {
            self.refresh(&repo, cx);
        }
    }

    fn changed(&mut self, data: &serde_json::Value, cx: &mut Context<Self>) {
        let Ok(notice) = serde_json::from_value::<GithubIssueChangedNotice>(data.clone()) else {
            return;
        };
        if Some(&notice.project_id) != self.project.as_ref() {
            return;
        }
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let params = params(&notice.project_id, &notice.repo);
            let read = workbench.request::<GithubIssueSnapshotGet>(&params).await;
            let _ = this.update(cx, |this, cx| {
                this.ingest(&notice.project_id, &notice.repo, read, cx);
                let numbers = [notice.changed, notice.removed].concat();
                if !numbers.is_empty() {
                    cx.emit(IssueEvent::Changed {
                        repo: notice.repo,
                        numbers,
                    });
                }
            });
        })
        .detach();
    }
}

fn params(project: &str, repo: &str) -> GithubIssueSnapshotGetParams {
    GithubIssueSnapshotGetParams {
        project_id: project.to_string(),
        repo: repo.to_string(),
    }
}
