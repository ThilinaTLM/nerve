//! The shared pull request model: each GitHub repository's cached snapshot
//! (`github.pr.snapshot.get`), the watch the daemon is asked to keep
//! (`github.pr.watch.sync` / `clear`, merged from every surface's
//! [`Interest`]), refreshes on `github.pr.changed`, the remembered panel
//! preferences, and the operations on a PR (check out, merge). The Pull
//! Requests panel, the PR tabs and the Git panel read it. A port of the web's
//! `pr-store.svelte.ts`, `pr-panel-state.svelte.ts` and `pr-merge.svelte.ts`.
//!
//! The pure parts are GPUI-free and unit-tested: [`filters`], [`checks`],
//! [`merge`], [`detail`], [`overview`], [`status`] and [`watch`].
//!
//! A failed operation is logged; the daemon reports checkout and merge
//! failures itself, as activities in the header notifications.

pub mod checks;
pub mod detail;
pub mod filters;
pub mod issues;
pub mod merge;
pub mod overview;
mod search;
pub mod status;
pub mod watch;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Task};
use nerve_client::Client;
use nerve_client::contracts::operations::{
    GitOperationStart, GitWorktreeRemove, GithubPrCoreGet, GithubPrMerge, GithubPrOverviewGet,
    GithubPrRefresh, GithubPrSnapshotGet, GithubPrWatchClear, GithubPrWatchSync,
};
use nerve_client::contracts::{
    GitWorkspaceSnapshotGetResultSummariesItem as Repo, GithubPr, GithubPrChangedNotice,
    GithubPrCore, GithubPrOverview, GithubPrSnapshot, GithubPrSnapshotGetParams,
    GithubPrWatchSyncParams,
};
use serde_json::json;

use self::filters::{Checkout, CheckoutGroup, Preferences, group_checkouts};
use self::merge::{CheckoutKind, FollowUp, Method, pr_checkout};
use self::overview::{Overview, RepoInput, overview};
use self::watch::{Interest, accepts, merge_interests, plan};
use crate::git::GitWorkspace;
use crate::hub::{Hub, HubEvent};
use crate::local_storage::LocalStorage;
use crate::open_tabs::OpenTabs;
use crate::project_index::ProjectIndex;

/// What dependants (the PR tabs) react to.
pub enum PrEvent {
    /// These PRs of `repo` changed (their summary or checks, or a merge).
    Changed { repo: String, numbers: Vec<u64> },
}

impl EventEmitter<PrEvent> for PrModel {}

/// How long interest changes are batched before they reach the daemon.
const DELIVERY_DELAY: Duration = Duration::from_millis(80);

/// One repository's cached state.
#[derive(Default)]
struct RepoState {
    snapshot: Option<GithubPrSnapshot>,
    loading: bool,
    refreshing: bool,
    error: Option<String>,
    /// The daemon restarted: its revisions start over, so the next snapshot
    /// is taken whatever the held revision.
    reset_revision: bool,
}

/// What one delivery round sends.
struct Work {
    project: String,
    /// The previous project's watches to drop.
    stale: Option<(String, Vec<String>)>,
    clear: Vec<String>,
    sync: Vec<Interest>,
}

pub struct PrModel {
    workbench: Client,
    git: Entity<GitWorkspace>,
    project: Option<String>,
    groups: Vec<CheckoutGroup>,
    repos: HashMap<String, RepoState>,
    /// The panel is shown: its list is wanted.
    panel_visible: bool,
    /// PR tabs of the project, and the focused one.
    tabs: Vec<(String, u64)>,
    active_tab: Option<(String, u64)>,
    /// Other surfaces' demand, by owner.
    external: HashMap<&'static str, Vec<Interest>>,
    sent_project: Option<String>,
    sent: BTreeMap<String, Interest>,
    dirty: bool,
    delivering: bool,
    delivery: Option<Task<()>>,
    merging: HashSet<(String, u64)>,
    preferences: HashMap<String, Preferences>,
    /// By repository.
    searches: HashMap<String, search::Search>,
}

fn preferences_key(project: &str) -> String {
    format!("git.prPanel.v1:{project}")
}

fn message(error: &nerve_client::ClientError) -> String {
    match error {
        nerve_client::ClientError::Protocol { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

impl PrModel {
    /// Follows `hub`: its selected project and PR tabs, workbench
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
                let tabs = open.read(cx).tabs();
                let (open, active) = (tabs.pull_requests(), tabs.active_pull_request());
                this.follow(project, open, active, cx);
            }
        };
        let on_tabs = follow.clone();
        cx.observe(index, move |this, _, cx| follow(this, cx))
            .detach();
        cx.observe(open, move |this, _, cx| on_tabs(this, cx))
            .detach();
        cx.observe(git, |this, _, cx| this.groups_changed(cx))
            .detach();
        cx.subscribe(hub, |this, _, event, cx| match event {
            HubEvent::WorkbenchConnected => this.reconnected(cx),
            HubEvent::WorkbenchNotice { event_type, data } if event_type == "github.pr.changed" => {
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
            tabs: Vec::new(),
            active_tab: None,
            external: HashMap::new(),
            sent_project: None,
            sent: BTreeMap::new(),
            dirty: false,
            delivering: false,
            delivery: None,
            merging: HashSet::new(),
            preferences: HashMap::new(),
            searches: HashMap::new(),
        }
        // The hub is still being built: its first notification brings the
        // project and tabs.
    }

    // ---------- reading ----------

    pub fn snapshot(&self, repo: &str) -> Option<&GithubPrSnapshot> {
        self.repos.get(repo)?.snapshot.as_ref()
    }

    pub fn pr(&self, repo: &str, number: u64) -> Option<&GithubPr> {
        let found = self.searches.get(repo).map(|s| s.prs.as_slice());
        self.snapshot(repo)?
            .prs
            .iter()
            .chain(found.unwrap_or_default())
            .find(|pr| pr.number as u64 == number)
    }

    /// The pull request of `checkout`'s branch, from the snapshot of `repo`.
    pub fn branch_pr(&self, repo: &str, checkout: &Repo) -> Option<&GithubPr> {
        let branch = checkout
            .current_branch
            .as_deref()
            .filter(|_| !checkout.detached)?;
        filters::branch_pr(self.snapshot(repo)?, branch, checkout.on_base_branch)
    }

    /// The panel's view: every GitHub repository of the project.
    pub fn overview(&self) -> Overview<'_> {
        let inputs: Vec<RepoInput> = self
            .groups
            .iter()
            .map(|group| {
                let state = self.repos.get(&group.repository);
                let snapshot = state.and_then(|s| s.snapshot.as_ref());
                let found = (self.narrowing().is_some() && snapshot.is_some_and(|s| s.truncated))
                    .then(|| {
                        let search = self.searches.get(&group.repository);
                        search.map_or(&[][..], |s| s.prs.as_slice())
                    });
                RepoInput {
                    group,
                    found,
                    snapshot,
                    loading: state.is_some_and(|s| s.loading),
                    refreshing: state.is_some_and(|s| s.refreshing),
                    error: state.and_then(|s| s.error.as_deref()),
                }
            })
            .collect();
        overview(&inputs)
    }

    pub fn is_merging(&self, repo: &str, number: u64) -> bool {
        self.merging.contains(&(repo.to_string(), number))
    }

    /// Where `head_ref_name` is checked out among `repo`'s worktrees.
    pub fn checkout_of(
        &self,
        repo: &str,
        head_ref_name: &str,
        cx: &App,
    ) -> Option<(CheckoutKind, Repo)> {
        let git = self.git.read(cx);
        let summaries = &git.snapshot()?.summaries;
        pr_checkout(summaries, repo, head_ref_name).map(|(kind, repo)| (kind, repo.clone()))
    }

    // ---------- preferences ----------

    pub fn preferences(&mut self, project: &str, cx: &App) -> Preferences {
        self.preferences
            .entry(project.to_string())
            .or_insert_with(|| {
                LocalStorage::get::<Preferences>(cx, &preferences_key(project)).unwrap_or_default()
            })
            .clone()
    }

    pub fn set_preferences(
        &mut self,
        project: &str,
        preferences: Preferences,
        cx: &mut Context<Self>,
    ) {
        let normalized = Preferences {
            quick: preferences.quick,
            filters: preferences.filters.normalized(),
        };
        LocalStorage::set(cx, &preferences_key(project), &normalized);
        self.preferences.insert(project.to_string(), normalized);
        self.search_truncated(cx);
        cx.notify();
    }

    // ---------- demand ----------

    /// The PR list is on screen (the panel is the shown panel of an open dock).
    pub fn set_panel_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.panel_visible != visible {
            self.panel_visible = visible;
            self.schedule(cx);
        }
    }

    /// Another surface's demand (the Git panel's card), replacing
    /// its earlier one.
    pub fn set_interests(
        &mut self,
        owner: &'static str,
        interests: Vec<Interest>,
        cx: &mut Context<Self>,
    ) {
        if interests.is_empty() {
            self.external.remove(owner);
        } else {
            self.external.insert(owner, interests);
        }
        self.schedule(cx);
    }

    fn follow(
        &mut self,
        project: Option<String>,
        tabs: Vec<(String, u64)>,
        active: Option<(String, u64)>,
        cx: &mut Context<Self>,
    ) {
        let project_changed = project != self.project;
        if project_changed {
            self.project = project;
            self.repos.clear();
            self.searches.clear();
            self.groups.clear();
            self.external.clear();
        }
        let tabs_changed = tabs != self.tabs || active != self.active_tab;
        self.tabs = tabs;
        self.active_tab = active;
        if project_changed {
            self.groups_changed(cx);
        } else if tabs_changed {
            self.schedule(cx);
        }
    }

    /// The git snapshot or a repository's remote changed: regroup.
    fn groups_changed(&mut self, cx: &mut Context<Self>) {
        let checkouts: Vec<Checkout> = self
            .git
            .read(cx)
            .snapshot()
            .filter(|g| Some(&g.project_id) == self.project.as_ref())
            .map(|g| {
                g.summaries
                    .iter()
                    .filter(|r| r.has_github_remote)
                    .map(|r| Checkout {
                        relative_path: r.relative_path.clone(),
                        name: r.name.clone(),
                        current_branch: r.current_branch.clone(),
                        repository_url: self
                            .snapshot(&r.relative_path)
                            .and_then(|s| s.repository_url.clone()),
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.groups = group_checkouts(&checkouts);
        self.schedule(cx);
        cx.notify();
    }

    fn wanted(&self) -> BTreeMap<String, Interest> {
        let mut by_repo: HashMap<String, Vec<Interest>> = HashMap::new();
        let mut add = |interest: Interest| {
            by_repo
                .entry(interest.repo.clone())
                .or_default()
                .push(interest);
        };
        if self.panel_visible {
            for group in &self.groups {
                add(Interest {
                    repo: group.repository.clone(),
                    visible: true,
                    list: true,
                    ..Default::default()
                });
            }
        }
        let mut tab_repos: Vec<&String> = self.tabs.iter().map(|(r, _)| r).collect();
        tab_repos.sort();
        tab_repos.dedup();
        for repo in tab_repos {
            add(Interest {
                repo: repo.clone(),
                visible: true,
                prs: self
                    .tabs
                    .iter()
                    .filter(|(r, _)| r == repo)
                    .map(|(_, n)| *n)
                    .collect(),
                active_pr: self
                    .active_tab
                    .as_ref()
                    .filter(|(r, _)| r == repo)
                    .map(|(_, n)| *n),
                ..Default::default()
            });
        }
        for interests in self.external.values() {
            for interest in interests {
                add(interest.clone());
            }
        }
        by_repo
            .into_iter()
            .filter_map(|(repo, list)| {
                let refs: Vec<&Interest> = list.iter().collect();
                merge_interests(&refs, true).map(|merged| (repo, merged))
            })
            .collect()
    }

    // ---------- delivery ----------

    /// Sends the merged demand after a short pause, one round at a time so a
    /// clear never overtakes a sync.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        if self.delivering {
            return;
        }
        self.delivering = true;
        self.delivery = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELIVERY_DELAY).await;
            loop {
                let Ok((work, workbench)) = this.update(cx, |this, _| {
                    let work = this.take_work();
                    if work.is_none() {
                        this.delivering = false;
                    }
                    (work, this.workbench.clone())
                }) else {
                    return;
                };
                let Some(work) = work else { return };
                if let Some((project, repos)) = &work.stale {
                    for repo in repos {
                        let params = GithubPrSnapshotGetParams {
                            project_id: project.clone(),
                            repo: repo.clone(),
                        };
                        let _ = workbench.request::<GithubPrWatchClear>(&params).await;
                    }
                }
                for repo in &work.clear {
                    let params = GithubPrSnapshotGetParams {
                        project_id: work.project.clone(),
                        repo: repo.clone(),
                    };
                    if let Err(e) = workbench.request::<GithubPrWatchClear>(&params).await {
                        tracing::debug!("github.pr.watch.clear: {e}");
                    }
                }
                let mut sent = Vec::new();
                for interest in &work.sync {
                    let params = sync_params(&work.project, interest);
                    match workbench.request::<GithubPrWatchSync>(&params).await {
                        Ok(_) => {
                            sent.push(interest.clone());
                            let read = fetch(&workbench, &work.project, &interest.repo).await;
                            let _ = this.update(cx, |this, cx| {
                                this.ingest(&work.project, &interest.repo, read, cx)
                            });
                        }
                        Err(e) => tracing::debug!("github.pr.watch.sync: {e}"),
                    }
                }
                let _ = this.update(cx, |this, _| {
                    for repo in &work.clear {
                        this.sent.remove(repo);
                    }
                    for interest in sent {
                        this.sent.insert(interest.repo.clone(), interest);
                    }
                });
            }
        }));
    }

    /// The next round's work, or `None` when nothing changed.
    fn take_work(&mut self) -> Option<Work> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let mut stale = None;
        if self.sent_project != self.project {
            if let Some(old) = self.sent_project.take()
                && !self.sent.is_empty()
            {
                stale = Some((old, self.sent.keys().cloned().collect()));
            }
            self.sent.clear();
            self.sent_project = self.project.clone();
        }
        let Some(project) = self.project.clone() else {
            // Nothing to watch; the stale ones still need clearing.
            return stale.map(|stale| Work {
                project: String::new(),
                stale: Some(stale),
                clear: Vec::new(),
                sync: Vec::new(),
            });
        };
        let round = plan(&self.wanted(), &self.sent);
        Some(Work {
            project,
            stale,
            clear: round.clear,
            sync: round.sync,
        })
    }

    fn reconnected(&mut self, cx: &mut Context<Self>) {
        // A restarted daemon owns a new revision sequence and no watches.
        for state in self.repos.values_mut() {
            state.reset_revision = true;
        }
        self.sent.clear();
        self.schedule(cx);
        let interested: Vec<String> = self.wanted().into_keys().collect();
        for repo in interested {
            self.read(&repo, cx);
        }
    }

    // ---------- snapshots ----------

    /// Reads a repository's snapshot (the first read shows the loading state).
    pub fn read(&mut self, repo: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let state = self.repos.entry(repo.to_string()).or_default();
        state.loading = state.snapshot.is_none();
        let (workbench, repo) = (self.workbench.clone(), repo.to_string());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let read = fetch(&workbench, &project, &repo).await;
            let _ = this.update(cx, |this, cx| this.ingest(&project, &repo, read, cx));
        })
        .detach();
    }

    fn ingest(
        &mut self,
        project: &str,
        repo: &str,
        read: Result<GithubPrSnapshot, nerve_client::ClientError>,
        cx: &mut Context<Self>,
    ) {
        if self.project.as_deref() != Some(project) {
            return;
        }
        let state = self.repos.entry(repo.to_string()).or_default();
        state.loading = false;
        state.refreshing = false;
        match read {
            Ok(snapshot) => {
                let held = state
                    .snapshot
                    .as_ref()
                    .filter(|_| !state.reset_revision)
                    .map(|s| s.revision);
                if accepts(held, snapshot.revision) {
                    if held != Some(snapshot.revision)
                        && let Some(search) = self.searches.get_mut(repo)
                    {
                        search.stale = true;
                    }
                    state.snapshot = Some(snapshot);
                    state.reset_revision = false;
                }
                state.error = None;
            }
            Err(e) => {
                tracing::debug!("github.pr.snapshot.get: {e}");
                state.error = Some(message(&e));
            }
        }
        self.groups_changed(cx);
        // The saved filters count before the panel is first drawn.
        self.preferences(project, cx);
        self.search_truncated(cx);
    }

    /// Probes GitHub now for `repo` (and `number`'s summary).
    pub fn refresh(&mut self, repo: &str, number: Option<u64>, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        self.repos.entry(repo.to_string()).or_default().refreshing = true;
        cx.notify();
        let (workbench, repo) = (self.workbench.clone(), repo.to_string());
        cx.spawn(async move |this, cx| {
            let params = nerve_client::contracts::GithubPrRefreshParams {
                number: number.filter(|n| *n > 0),
                project_id: project.clone(),
                repo: repo.clone(),
            };
            let read = workbench.request::<GithubPrRefresh>(&params).await;
            let _ = this.update(cx, |this, cx| this.ingest(&project, &repo, read, cx));
        })
        .detach();
    }

    /// Probes every GitHub repository of the project.
    pub fn refresh_all(&mut self, cx: &mut Context<Self>) {
        let repos: Vec<String> = self.groups.iter().map(|g| g.repository.clone()).collect();
        for repo in repos {
            self.refresh(&repo, None, cx);
        }
    }

    fn changed(&mut self, data: &serde_json::Value, cx: &mut Context<Self>) {
        let Ok(notice) = serde_json::from_value::<GithubPrChangedNotice>(data.clone()) else {
            return;
        };
        if Some(&notice.project_id) != self.project.as_ref() {
            return;
        }
        let (project, repo) = (notice.project_id.clone(), notice.repo.clone());
        let mut numbers: Vec<u64> = notice
            .changed
            .iter()
            .chain(&notice.checks_changed)
            .copied()
            .collect();
        numbers.sort_unstable();
        numbers.dedup();
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let mut read = fetch(&workbench, &project, &repo).await;
            if read.as_ref().is_ok_and(|s| s.revision < notice.revision) {
                read = fetch(&workbench, &project, &repo).await;
            }
            let _ = this.update(cx, |this, cx| {
                this.ingest(&project, &repo, read, cx);
                cx.emit(PrEvent::Changed {
                    repo: repo.clone(),
                    numbers,
                });
            });
        })
        .detach();
    }

    // ---------- operations ----------

    /// Checks the PR's head branch out in `repo`. The daemon runs it as an
    /// activity and reports its outcome there.
    pub fn checkout(&self, repo: &str, number: u64, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let params =
            json!({ "projectId": project, "repo": repo, "kind": "checkout", "number": number });
        let repo = repo.to_string();
        let workbench = self.workbench.clone();
        cx.background_spawn(async move {
            if let Err(e) = workbench.request_json::<GitOperationStart>(params).await {
                tracing::warn!(project_id = %project, repo = %repo, "checking out the pull request: {e}");
            }
        })
        .detach();
    }

    /// Head and mergeability for merging outside the PR tab (the list's menu).
    pub fn load_merge_info(
        &self,
        repo: &str,
        number: u64,
        cx: &mut Context<Self>,
    ) -> Task<Result<(GithubPrCore, GithubPrOverview), String>> {
        let project = self.project.clone().unwrap_or_default();
        let workbench = self.workbench.clone();
        let params = nerve_client::contracts::GithubPrInitialGetParams {
            number: number.max(1),
            project_id: project,
            repo: repo.to_string(),
        };
        cx.background_spawn(async move {
            let core = workbench.request::<GithubPrCoreGet>(&params);
            let overview = workbench.request::<GithubPrOverviewGet>(&params);
            let (core, overview) = futures::join!(core, overview);
            Ok((
                core.map_err(|e| message(&e))?,
                overview.map_err(|e| message(&e))?,
            ))
        })
    }

    /// Merges at `core.head_ref_oid`, then runs the local follow-up: the
    /// primary checkout switches to the base branch and pulls, a linked
    /// worktree is removed.
    pub fn merge(
        &mut self,
        repo: &str,
        core: GithubPrCore,
        method: Method,
        follow_up: FollowUp,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let number = core.number as u64;
        let key = (repo.to_string(), number);
        if !self.merging.insert(key.clone()) {
            return;
        }
        cx.notify();
        let workbench = self.workbench.clone();
        let repo = repo.to_string();
        cx.spawn(async move |this, cx| {
            let params = json!({
                "projectId": project, "repo": repo, "number": number,
                "method": method.name(), "expectedHeadOid": core.head_ref_oid,
            });
            let merged = workbench.request_json::<GithubPrMerge>(params).await;
            if let Err(e) = &merged {
                // The daemon reports a rejected merge as a failed activity.
                tracing::warn!(project_id = %project, repo = %repo, "merging pull request #{number}: {e}");
            }
            if merged.is_ok() {
                let target = this
                    .update(cx, |this, cx| {
                        this.merged(&repo, number, cx);
                        this.checkout_of(&repo, &core.head_ref_name, cx)
                    })
                    .ok()
                    .flatten();
                match (follow_up, target) {
                    (FollowUp::RemoveWorktree, Some((CheckoutKind::Linked, linked))) => {
                        // Uncommitted changes keep the worktree.
                        let params = json!({
                            "projectId": project, "repo": linked.relative_path,
                            "force": false, "deleteBranch": true,
                        });
                        if let Err(e) = workbench.request_json::<GitWorktreeRemove>(params).await {
                            tracing::warn!(project_id = %project, repo = %linked.relative_path, "removing the merged worktree: {e}");
                        }
                    }
                    (FollowUp::SwitchBaseAndPull, Some((CheckoutKind::Primary, primary))) => {
                        let params = json!({
                            "projectId": project, "repo": primary.relative_path,
                            "kind": "switchBaseAndPull", "baseBranch": core.base_ref_name,
                        });
                        if let Err(e) = workbench.request_json::<GitOperationStart>(params).await {
                            tracing::warn!(project_id = %project, repo = %primary.relative_path, "updating the local branch after the merge: {e}");
                        }
                    }
                    _ => {}
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.merging.remove(&key);
                if merged.is_ok() {
                    this.refresh(&repo, Some(number), cx);
                    cx.emit(PrEvent::Changed {
                        repo: repo.clone(),
                        numbers: vec![number],
                    });
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows the PR as merged right away; the refresh confirms it.
    fn merged(&mut self, repo: &str, number: u64, cx: &mut Context<Self>) {
        if let Some(pr) = self
            .repos
            .get_mut(repo)
            .and_then(|s| s.snapshot.as_mut())
            .and_then(|s| s.prs.iter_mut().find(|p| p.number as u64 == number))
        {
            pr.state = "MERGED".into();
        }
        cx.notify();
    }
}

fn sync_params(project: &str, interest: &Interest) -> GithubPrWatchSyncParams {
    GithubPrWatchSyncParams {
        active_pr: interest.active_pr.filter(|n| *n > 0),
        branch: interest.branch.clone(),
        list: interest.list,
        project_id: project.to_string(),
        prs: interest.prs.iter().copied().filter(|n| *n > 0).collect(),
        repo: interest.repo.clone(),
        visible: interest.visible,
    }
}

async fn fetch(
    workbench: &Client,
    project: &str,
    repo: &str,
) -> Result<GithubPrSnapshot, nerve_client::ClientError> {
    workbench
        .request::<GithubPrSnapshotGet>(&GithubPrSnapshotGetParams {
            project_id: project.to_string(),
            repo: repo.to_string(),
        })
        .await
}
