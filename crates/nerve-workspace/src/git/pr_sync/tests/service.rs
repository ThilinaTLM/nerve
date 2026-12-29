use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use nerve_contracts::{GithubPr, GithubPrSyncStatus, GithubPrWatchSyncParams};
use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::super::{PrSource, PrSyncService};
use super::pr;
use crate::git::sync::BranchChange;
use crate::git::{Error, PrAvailability, PrSummaries};
use crate::github::api::{ApiFailure, Probe};
use crate::ports::Notices;

const PROJECT: &str = "proj_test";

/// Every path is a clone of `github.com/a/b` unless `remotes` says otherwise.
#[derive(Default)]
struct Source {
    remotes: Mutex<HashMap<String, String>>,
    unauthenticated: AtomicBool,
    /// The repository availability answers with, instead of the path's remote.
    moved: Mutex<Option<String>>,
    rate_limited: Mutex<Option<&'static str>>,
    rows: Mutex<Vec<GithubPr>>,
    truncated: AtomicBool,
    probes: Mutex<Vec<String>>,
    summaries: AtomicUsize,
    checked: Mutex<Vec<String>>,
}

impl Source {
    fn url_path(&self, repo: &str) -> String {
        let moved = self.moved.lock().expect("moved").clone();
        let remotes = self.remotes.lock().expect("remotes");
        moved.unwrap_or_else(|| remotes.get(repo).cloned().unwrap_or_else(|| "a/b".into()))
    }

    fn probes(&self) -> usize {
        self.probes.lock().expect("probes").len()
    }
}

fn unchanged() -> Probe {
    Probe::NotModified {
        headers: HeaderMap::new(),
    }
}

#[async_trait]
impl PrSource for Source {
    async fn remote_key(&self, _: &str, repo: &str) -> Option<String> {
        Some(format!("github.com/{}", self.url_path(repo)))
    }

    async fn availability(
        &self,
        _: CancellationToken,
        _: &str,
        repo: &str,
    ) -> Result<(PrAvailability, Option<String>), ApiFailure> {
        let url = format!("https://github.com/{}", self.url_path(repo));
        let status = match self.unauthenticated.load(Ordering::SeqCst) {
            true => PrAvailability::Unauthenticated,
            false => PrAvailability::Ready,
        };
        Ok((status, Some(url)))
    }

    async fn summaries(
        &self,
        _: CancellationToken,
        _: &str,
        _: &str,
        _: Option<Vec<u64>>,
        _: Vec<String>,
    ) -> Result<PrSummaries, ApiFailure> {
        self.summaries.fetch_add(1, Ordering::SeqCst);
        Ok(PrSummaries {
            prs: self.rows.lock().expect("rows").clone(),
            viewer: "viewer".into(),
            truncated: self.truncated.load(Ordering::SeqCst),
        })
    }

    async fn probe_pulls(
        &self,
        _: CancellationToken,
        _: &str,
        repo: &str,
        _: Option<String>,
    ) -> Result<Probe, ApiFailure> {
        self.probes.lock().expect("probes").push(repo.into());
        if let Some(retry) = *self.rate_limited.lock().expect("limit") {
            let mut headers = HeaderMap::new();
            headers.insert("retry-after", HeaderValue::from_static(retry));
            return Err(ApiFailure {
                error: Error::workflow(429, "GH_RATE_LIMITED", "Paused."),
                rate_limit: Some(headers),
            });
        }
        Ok(unchanged())
    }

    async fn probe_checks(
        &self,
        _: CancellationToken,
        _: &str,
        _: &str,
        sha: &str,
        _: (Option<String>, Option<String>),
    ) -> Result<(Probe, Probe), ApiFailure> {
        self.checked.lock().expect("checked").push(sha.into());
        Ok((unchanged(), unchanged()))
    }
}

#[derive(Default)]
struct Events(Mutex<Vec<Value>>);

impl Notices for Events {
    fn publish(&self, kind: &str, data: Value) {
        assert_eq!(kind, "github.pr.changed");
        self.0.lock().expect("events").push(data);
    }

    fn publish_ephemeral(&self, _: &str, _: Value) {
        unreachable!("pull request notices are replayed");
    }
}

struct Fixture {
    service: PrSyncService,
    source: Arc<Source>,
    events: Arc<Events>,
    now: Arc<AtomicI64>,
}

impl Fixture {
    fn new() -> Self {
        let source = Arc::new(Source::default());
        source.truncated.store(true, Ordering::SeqCst);
        *source.rows.lock().expect("rows") = vec![pr(1, "OPEN", "branch")];
        let events = Arc::new(Events::default());
        let now = Arc::new(AtomicI64::new(100_000));
        let clock = Arc::clone(&now);
        let service = PrSyncService::with_clock(
            source.clone(),
            events.clone(),
            crate::github::budget::Budgets::default(),
            Arc::new(move || clock.load(Ordering::SeqCst)),
        );
        Self {
            service,
            source,
            events,
            now,
        }
    }

    async fn refresh(&self, repo: &str) -> nerve_contracts::GithubPrSnapshot {
        self.service.refresh(PROJECT, repo, None).await
    }

    fn events(&self) -> Vec<Value> {
        self.events.0.lock().expect("events").clone()
    }

    fn rows(&self, rows: Vec<GithubPr>) {
        *self.source.rows.lock().expect("rows") = rows;
    }
}

fn watch(repo: &str, prs: &[u64], branch: Option<&str>) -> GithubPrWatchSyncParams {
    let mut params = json!({
        "projectId": PROJECT,
        "repo": repo,
        "visible": true,
        "list": true,
        "prs": prs,
    });
    if let Some(branch) = branch {
        params["branch"] = json!(branch);
    }
    serde_json::from_value(params).expect("a watch")
}

#[tokio::test]
async fn refresh_diffs_revisions_and_truncation() {
    let f = Fixture::new();
    assert_eq!(f.service.snapshot(PROJECT, ".").revision, 0);
    assert_eq!(f.source.probes(), 0);
    let first = f.refresh(".").await;
    assert_eq!((first.prs.len(), first.truncated), (1, true));
    assert_eq!(first.status, GithubPrSyncStatus::Fresh);
    let count = f.events().len();
    let second = f.refresh(".").await;
    assert_eq!(second.revision, first.revision);
    assert_eq!(f.events().len(), count);
    let mut changed = pr(1, "OPEN", "branch");
    changed.title = "Changed".into();
    f.rows(vec![changed]);
    f.source.truncated.store(false, Ordering::SeqCst);
    let third = f.refresh(".").await;
    assert_eq!(third.revision, first.revision + 1);
    assert!(!third.truncated);
    assert_eq!(f.events().last().expect("an event")["changed"], json!([1]));
    f.service.close().await;
}

#[tokio::test]
async fn closed_retention_follows_tabs_and_disconnect() {
    let f = Fixture::new();
    f.service.sync("one", watch(".", &[1], Some("branch")));
    f.rows(vec![pr(1, "MERGED", "branch")]);
    assert_eq!(f.refresh(".").await.prs.len(), 1);
    f.service.sync("one", watch(".", &[], Some("other")));
    assert!(f.service.snapshot(PROJECT, ".").prs.is_empty());
    f.service.release_owner("one");
    f.service.close().await;
}

#[tokio::test]
async fn overlapping_refreshes_share_one_probe() {
    let f = Fixture::new();
    tokio::join!(f.refresh("."), f.refresh("."), f.refresh("."));
    assert_eq!(f.source.probes(), 1);
    assert_eq!(f.source.summaries.load(Ordering::SeqCst), 1);
    f.service.close().await;
}

#[tokio::test]
async fn unauthenticated_repositories_are_never_probed() {
    let f = Fixture::new();
    f.source.unauthenticated.store(true, Ordering::SeqCst);
    let snapshot = f.refresh(".").await;
    assert_eq!(snapshot.status, GithubPrSyncStatus::Unauthenticated);
    assert_eq!(
        snapshot.repository_url.as_deref(),
        Some("https://github.com/a/b")
    );
    assert_eq!(f.source.probes(), 0);
    f.service.close().await;
}

#[tokio::test]
async fn a_rate_limit_blocks_the_host_until_the_retry_time() {
    let f = Fixture::new();
    for (repo, remote) in [("one", "a/one"), ("two", "a/two")] {
        let mut remotes = f.source.remotes.lock().expect("remotes");
        remotes.insert(repo.into(), remote.into());
    }
    *f.source.rate_limited.lock().expect("limit") = Some("120");
    let snapshot = f.refresh("one").await;
    assert_eq!(snapshot.status, GithubPrSyncStatus::RateLimited);
    assert_eq!(
        snapshot.retry_at.as_deref(),
        Some("1970-01-01T00:03:40.000Z")
    );
    f.service.signal(PROJECT, "one", None);
    f.refresh("one").await;
    f.refresh("two").await;
    assert_eq!(*f.source.probes.lock().expect("probes"), ["one"]);
    *f.source.rate_limited.lock().expect("limit") = None;
    f.now.fetch_add(121_000, Ordering::SeqCst);
    assert_eq!(f.refresh("two").await.status, GithubPrSyncStatus::Fresh);
    assert_eq!(*f.source.probes.lock().expect("probes"), ["one", "two"]);
    f.service.close().await;
}

#[tokio::test(start_paused = true)]
async fn signals_inside_the_debounce_window_make_one_probe() {
    let f = Fixture::new();
    for _ in 0..3 {
        f.service.signal(PROJECT, ".", None);
    }
    tokio::time::sleep(Duration::from_millis(1_999)).await;
    assert_eq!(f.source.probes(), 0);
    tokio::time::sleep(Duration::from_millis(2)).await;
    assert_eq!(f.source.probes(), 1);
    f.service.close().await;
}

#[tokio::test]
async fn a_changed_remote_drops_the_old_pull_requests() {
    let f = Fixture::new();
    f.refresh(".").await;
    f.source.unauthenticated.store(true, Ordering::SeqCst);
    *f.source.moved.lock().expect("moved") = Some("other/repo".into());
    let snapshot = f.refresh(".").await;
    assert_eq!(
        snapshot.repository_url.as_deref(),
        Some("https://github.com/other/repo")
    );
    assert_eq!(snapshot.status, GithubPrSyncStatus::Unauthenticated);
    assert_eq!(snapshot.updated_at, None);
    assert!(snapshot.prs.is_empty());
    f.service.close().await;
}

#[tokio::test]
async fn only_focused_or_pending_heads_are_probed() {
    let f = Fixture::new();
    let settled = |number, sha: &str, head| {
        let mut pr = pr(number, "OPEN", head);
        pr.head_sha = sha.into();
        pr.checks.total = 1;
        pr.checks.passed = 1;
        pr
    };
    f.rows(vec![
        settled(1, "aaa", "branch"),
        settled(2, "bbb", "other"),
    ]);
    f.service.sync("owner", watch(".", &[], None));
    f.refresh(".").await;
    assert!(f.source.checked.lock().expect("checked").is_empty());
    f.service.sync("owner", watch(".", &[], Some("other")));
    f.refresh(".").await;
    assert_eq!(*f.source.checked.lock().expect("checked"), ["bbb"]);
    f.service.close().await;
}

#[tokio::test]
async fn clones_of_one_remote_share_a_snapshot_and_events() {
    let f = Fixture::new();
    f.service.sync("one", watch("main", &[], None));
    f.service.sync("one", watch("wt", &[], None));
    f.refresh("main").await;
    assert_eq!(f.source.probes(), 1);
    let shared = f.service.snapshot(PROJECT, "wt");
    assert_eq!((shared.repo.as_str(), shared.prs.len()), ("wt", 1));
    let main = f.service.snapshot(PROJECT, "main");
    assert_eq!(main.revision, shared.revision);
    let repos: Vec<Value> = f.events().iter().map(|e| e["repo"].clone()).collect();
    assert!(repos.contains(&json!("main")) && repos.contains(&json!("wt")));
    // A path that joins later probes once and reads the shared snapshot.
    f.refresh("late").await;
    assert_eq!(f.source.probes(), 2);
    assert_eq!(f.service.snapshot(PROJECT, "late").prs.len(), 1);
    f.service.close().await;
}

#[tokio::test]
async fn the_reported_branch_retains_its_pull_request() {
    let f = Fixture::new();
    f.rows(vec![pr(1, "MERGED", "branch")]);
    assert!(f.refresh(".").await.prs.is_empty());
    let change = |branch: Option<&str>, previous| BranchChange {
        project_id: PROJECT.into(),
        repo: ".".into(),
        branch: branch.map(str::to_string),
        detached: branch.is_none(),
        previous,
    };
    f.service.branch_changed(change(Some("branch"), None));
    assert_eq!(f.refresh(".").await.prs.len(), 1);
    f.service
        .branch_changed(change(None, Some(Some("branch".into()))));
    f.refresh(".").await;
    assert!(f.service.snapshot(PROJECT, ".").prs.is_empty());
    f.service.close().await;
}
