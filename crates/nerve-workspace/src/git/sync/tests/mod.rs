use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex as StdMutex;

use async_trait::async_trait;
use nerve_contracts::{GitDiscoveryResponse, GitOverviewResponse, GitRepoSummary};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::time::sleep;

use super::policy::{DEBOUNCE_MS, STRUCTURE_CHECK_MS, UNCERTAIN_POLL_MS};
use super::*;

const PROJECT: &str = "proj_p";

fn summary(repo: &str, branch: &str, changes: u64) -> GitRepoSummary {
    serde_json::from_value(json!({
        "relativePath": repo, "absDir": format!("/p/{repo}"), "name": repo,
        "worktreeGroup": repo, "primaryWorktree": true, "isRepo": true,
        "currentBranch": branch, "detached": false, "ahead": null, "behind": null,
        "hasUpstream": false, "unpublishedCount": null, "stashCount": 1,
        "hasRemote": true, "hasGithubRemote": false, "baseBranch": "main",
        "onBaseBranch": true, "mergedToBase": false, "dirty": changes > 0,
        "changeCount": changes,
    }))
    .expect("summary")
}

#[derive(Default)]
struct Data {
    repos: BTreeMap<String, (String, u64)>,
    discoveries: u32,
    overviews: Vec<String>,
    summary_reads: Vec<String>,
    listings: u32,
    failing: BTreeSet<String>,
    watched: Vec<(String, Vec<String>)>,
    degraded: BTreeSet<String>,
    events: Vec<Value>,
    branches: Vec<BranchChange>,
    errors: Vec<Vec<String>>,
    signature: String,
}

struct Fake {
    data: StdMutex<Data>,
    /// Reads wait here.
    gate: Semaphore,
}

impl Fake {
    fn data(&self) -> std::sync::MutexGuard<'_, Data> {
        self.data.lock().expect("data")
    }
    fn add(&self, repo: &str) {
        self.data().repos.insert(repo.into(), ("main".into(), 0));
    }
    fn set(&self, repo: &str, branch: &str, changes: u64) {
        self.data()
            .repos
            .insert(repo.into(), (branch.into(), changes));
    }
    fn take_summary_reads(&self) -> Vec<String> {
        std::mem::take(&mut self.data().summary_reads)
    }
    async fn read(&self, repo: &str) -> Result<(String, u64), Error> {
        self.gate.acquire().await.expect("open").forget();
        self.gate.add_permits(1);
        let data = self.data();
        match data.repos.get(repo) {
            Some(state) if !data.failing.contains(repo) => Ok(state.clone()),
            _ => Err(ServiceError::internal("boom").into()),
        }
    }
}

#[async_trait]
impl WorkspaceReads for Fake {
    async fn discover_repos(&self, _: &str, _: bool) -> Result<GitDiscoveryResponse, Error> {
        let mut data = self.data();
        data.discoveries += 1;
        Ok(GitDiscoveryResponse {
            stale: None,
            project_is_repo: false,
            repos: data
                .repos
                .iter()
                .map(|(repo, (branch, changes))| summary(repo, branch, *changes))
                .collect(),
            errors: None,
        })
    }
    async fn overview(&self, _: &str, repo: &str) -> Result<GitOverviewResponse, Error> {
        self.data().overviews.push(repo.into());
        let (branch, changes) = self.read(repo).await?;
        let files: Vec<_> = (0..changes)
            .map(|i| json!({ "path": format!("f{i}"), "index": " ", "worktree": "M", "staged": false, "untracked": false }))
            .collect();
        Ok(serde_json::from_value(json!({
            "repo": summary(repo, &branch, changes), "baseBranch": "main",
            "onBaseBranch": true, "files": files, "stagedCount": 0,
            "unstagedCount": changes, "untrackedCount": 0, "recentCommits": [],
            "stashes": [{ "index": 0, "ref": "stash@{0}", "hash": "abcdefg", "message": "a", "relativeDate": "now" }],
        }))
        .expect("overview"))
    }
    async fn repo_summary(&self, _: &str, repo: &str) -> Result<GitRepoSummary, Error> {
        self.data().summary_reads.push(repo.into());
        let (branch, changes) = self.read(repo).await?;
        Ok(summary(repo, &branch, changes))
    }
    async fn list_repository_paths(&self, _: &str) -> Result<Vec<String>, Error> {
        let mut data = self.data();
        data.listings += 1;
        Ok(data.repos.keys().cloned().collect())
    }
    async fn resolve_repo_dir(&self, _: &str, repo: &str) -> Result<PathBuf, Error> {
        Ok(PathBuf::from(format!("/p/{repo}")))
    }
    async fn file_signature(&self, _: &Path, _: Vec<String>) -> String {
        self.data().signature.clone()
    }
}

#[async_trait]
impl RepositoryWatches for Fake {
    async fn set_repositories(
        &self,
        owner: &str,
        _: &str,
        repositories: Vec<(String, PathBuf)>,
    ) -> Result<std::collections::HashMap<String, bool>, Error> {
        let mut data = self.data();
        let names: Vec<String> = repositories.into_iter().map(|(repo, _)| repo).collect();
        data.watched.push((owner.into(), names.clone()));
        Ok(names
            .into_iter()
            .map(|repo| {
                let degraded = data.degraded.contains(&repo);
                (repo, degraded)
            })
            .collect())
    }
    async fn clear_repositories(&self, _: &str, _: &str) -> Result<(), Error> {
        Ok(())
    }
}

impl Notices for Fake {
    fn publish(&self, _: &str, data: Value) {
        self.data().events.push(data);
    }
    fn publish_ephemeral(&self, _: &str, _: Value) {}
}

impl SyncObserver for Fake {
    fn read_errors(&self, _: &str, errors: &[nerve_contracts::GitProjectReadError]) {
        let repos = errors.iter().map(|error| error.repo.clone()).collect();
        self.data().errors.push(repos);
    }
    fn branch_changed(&self, change: BranchChange) {
        self.data().branches.push(change);
    }
}

fn fixture(concurrency: usize, repos: &[&str]) -> (GitWorkspaceSync, Arc<Fake>) {
    let fake = Arc::new(Fake {
        data: StdMutex::default(),
        gate: Semaphore::new(1),
    });
    for repo in repos {
        fake.add(repo);
    }
    let service = GitWorkspaceSync::with_concurrency(
        fake.clone(),
        fake.clone(),
        fake.clone(),
        fake.clone(),
        concurrency,
    );
    (service, fake)
}

async fn tick(ms: u64) {
    sleep(Duration::from_millis(ms + 1)).await;
}

async fn demand(
    service: &GitWorkspaceSync,
    owner: &str,
    visible: bool,
    detail: &[&str],
    hint: Option<&str>,
) -> GitWorkspaceWatchSyncResult {
    let result = service
        .sync(
            owner,
            GitWorkspaceWatchSyncParams {
                project_id: PROJECT.into(),
                visible,
                detail: Some(detail.iter().map(|repo| (*repo).to_owned()).collect()),
                hint: hint.map(str::to_owned),
            },
        )
        .await
        .expect("sync");
    tick(1).await;
    result
}

async fn paths(service: &GitWorkspaceSync) -> Vec<String> {
    let view = service.snapshot(PROJECT).await.expect("snapshot");
    view.summaries
        .into_iter()
        .map(|summary| summary.relative_path)
        .collect()
}

#[tokio::test(start_paused = true)]
async fn nothing_is_read_without_demand_and_notices_only_mark() {
    let (service, fake) = fixture(2, &["api"]);
    service.on_notice(PROJECT, "api", false, false);
    service.mark_dirty(PROJECT, "api", false);
    assert_eq!(service.mutated(PROJECT, "api").await, 0);
    tick(5_000).await;
    let data = fake.data();
    assert_eq!(data.discoveries, 0);
    assert!(data.summary_reads.is_empty() && data.events.is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_revision_moves_only_with_content_and_bursts_coalesce() {
    let (service, fake) = fixture(2, &["api", "ui"]);
    let first = demand(&service, "s1", true, &[], None).await;
    assert!(!first.degraded);
    assert_eq!(paths(&service).await, ["api", "ui"]);
    assert!(fake.take_summary_reads().is_empty(), "discovery read them");
    let events = fake.data().events.len();
    service.on_notice(PROJECT, "api", false, false);
    tick(DEBOUNCE_MS).await;
    assert_eq!(fake.take_summary_reads(), ["api"]);
    assert_eq!(fake.data().events.len(), events, "nothing changed");

    fake.set("api", "main", 2);
    for _ in 0..5 {
        service.on_notice(PROJECT, "api", false, false);
        tick(50).await;
    }
    tick(DEBOUNCE_MS).await;
    assert_eq!(fake.take_summary_reads(), ["api"]);
    let event = fake.data().events.last().cloned().expect("event");
    assert_eq!(event["repos"], json!(["api"]));

    // A change while a read runs yields exactly one follow-up.
    fake.gate.acquire().await.expect("open").forget();
    service.on_notice(PROJECT, "api", false, false);
    tick(DEBOUNCE_MS).await;
    service.on_notice(PROJECT, "api", false, false);
    service.on_notice(PROJECT, "api", false, false);
    fake.gate.add_permits(1);
    tick(1_000).await;
    assert_eq!(fake.take_summary_reads(), ["api", "api"]);
    service.close().await;
}

#[tokio::test(start_paused = true)]
async fn only_wanted_detail_reads_files_and_content_edits_move_its_revision() {
    let (service, fake) = fixture(2, &["api", "ui"]);
    fake.set("ui", "main", 1);
    demand(&service, "s1", false, &["ui"], None).await;
    let before = service.detail(PROJECT, "ui").await.expect("detail");
    assert_eq!(before.files.len(), 1);
    assert!(fake.data().summary_reads.is_empty());
    assert!(!fake.data().overviews.contains(&"api".to_owned()));
    service.on_notice(PROJECT, "ui", false, false);
    tick(DEBOUNCE_MS).await;
    let same = service.detail(PROJECT, "ui").await.expect("detail");
    assert_eq!(same.revision, before.revision);
    fake.data().signature = "f0:5:200".into();
    service.on_notice(PROJECT, "ui", false, false);
    tick(DEBOUNCE_MS).await;
    let after = service.detail(PROJECT, "ui").await.expect("detail");
    assert!(after.revision > before.revision);
    assert_eq!(after.files, before.files);
    let event = fake.data().events.last().cloned().expect("event");
    assert_eq!(event["detail"], json!(["ui"]));
    service.clear("s1", PROJECT).await;
    let held = service.lock().projects[0]
        .repos
        .iter()
        .any(|r| r.detail.is_some());
    assert!(!held, "released");
    service.close().await;
}

#[tokio::test(start_paused = true)]
async fn demand_drives_watches_and_uncertain_scopes_are_polled() {
    let (service, fake) = fixture(2, &["api", "ui"]);
    fake.data().degraded.insert("ui".into());
    demand(&service, "s1", true, &[], None).await;
    tick(10).await;
    let watched = fake.data().watched.clone();
    // The first call precedes discovery.
    let all = vec!["api".to_owned(), "ui".to_owned()];
    assert_eq!(watched, [("s1".to_owned(), vec![]), ("s1".to_owned(), all)]);
    assert!(demand(&service, "s1", true, &[], None).await.degraded);
    assert_eq!(fake.data().watched.len(), 2, "unchanged demand is not sent");
    fake.take_summary_reads();
    tick(UNCERTAIN_POLL_MS - 1_000).await;
    assert!(fake.take_summary_reads().is_empty());
    tick(2_000 + DEBOUNCE_MS).await;
    assert_eq!(fake.take_summary_reads(), ["ui"]);
    tick(1_000).await;
    service.on_notice(PROJECT, "api", true, false);
    tick(DEBOUNCE_MS).await;
    assert_eq!(fake.take_summary_reads(), ["api"]);
    tick(10_000).await;
    assert!(fake.take_summary_reads().is_empty());

    demand(&service, "s2", true, &[], None).await;
    service.release_owner("s1");
    service.on_notice(PROJECT, "api", false, false);
    tick(DEBOUNCE_MS).await;
    assert_eq!(fake.take_summary_reads(), ["api"], "shared demand stays");
    service.release_owner("s2");
    service.on_notice(PROJECT, "api", false, false);
    tick(120_000).await;
    assert!(fake.take_summary_reads().is_empty());
    service.close().await;
}

#[tokio::test(start_paused = true)]
async fn mutations_read_first_and_answer_with_the_including_revision() {
    let (service, fake) = fixture(2, &["api"]);
    demand(&service, "s1", true, &[], None).await;
    let before = service.snapshot(PROJECT).await.expect("snapshot").revision;
    fake.set("api", "feature", 0);
    assert_eq!(service.mutated(PROJECT, "api").await, before + 1);
    let branches = fake.data().branches.clone();
    assert_eq!(branches[0].previous, None);
    assert_eq!(branches[1].previous, Some(Some("main".into())));
    assert_eq!(branches[1].branch.as_deref(), Some("feature"));

    fake.data().failing.insert("api".into());
    service
        .refresh(PROJECT, Some("api"), true)
        .await
        .expect("refresh");
    let view = service.snapshot(PROJECT).await.expect("snapshot");
    assert_eq!(view.errors.len(), 1);
    assert_eq!(view.summaries.len(), 1, "the last summary stays");
    assert_eq!(view.stale_repos, ["api"]);
    assert_eq!(fake.data().errors, [vec!["api".to_owned()]]);
    service.close().await;
    assert!(service.snapshot(PROJECT).await.is_err());
}

#[tokio::test(start_paused = true)]
async fn worktree_notices_and_the_structure_check_rediscover() {
    let (service, fake) = fixture(2, &["api"]);
    demand(&service, "s1", true, &[], None).await;
    assert_eq!(fake.data().discoveries, 1);
    fake.add("api-wt");
    service.on_notice(PROJECT, "api", false, true);
    tick(100).await;
    assert_eq!(fake.data().discoveries, 2);
    assert_eq!(paths(&service).await, ["api", "api-wt"]);
    fake.add("fresh");
    tick(STRUCTURE_CHECK_MS - 5_000).await;
    assert_eq!(fake.data().discoveries, 2);
    tick(6_000).await;
    assert_eq!(fake.data().discoveries, 3);
    let listings = fake.data().listings;
    tick(STRUCTURE_CHECK_MS + 1_000).await;
    assert_eq!(fake.data().discoveries, 3);
    assert!(fake.data().listings > listings);

    fake.data().repos.remove("fresh");
    fake.add("new");
    service.refresh(PROJECT, None, true).await.expect("refresh");
    assert_eq!(paths(&service).await, ["api", "api-wt", "new"]);
    service.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_removed_worktree_leaves_even_while_its_detail_is_wanted() {
    let (service, fake) = fixture(2, &["api", "api-wt"]);
    demand(&service, "s1", true, &["api-wt"], None).await;
    tick(1_000).await;
    fake.data().repos.remove("api-wt");
    service.on_notice(PROJECT, "api", false, true);
    tick(1_000).await;
    assert_eq!(paths(&service).await, ["api"]);
    demand(&service, "s1", true, &["api-wt"], None).await;
    tick(1_000).await;
    let view = service.snapshot(PROJECT).await.expect("snapshot");
    assert!(view.errors.is_empty());
    assert!(fake.data().errors.is_empty());
    service.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_project_refresh_reads_wanted_detail_after_discovery() {
    let (service, fake) = fixture(1, &["api"]);
    demand(&service, "s1", true, &["api"], None).await;
    tick(1_000).await;
    let overviews = fake.data().overviews.len();
    assert!(overviews > 0);
    service.refresh(PROJECT, None, true).await.expect("refresh");
    assert_eq!(fake.data().overviews.len(), overviews + 1);
    service.close().await;
}
