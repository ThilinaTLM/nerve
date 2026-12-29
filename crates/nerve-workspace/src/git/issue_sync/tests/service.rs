use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use nerve_contracts::{GithubIssue, GithubPrSyncStatus as Status};
use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{IssueSource, IssueSync};
use crate::git::{Error, IssueList, PrAvailability};
use crate::github::api::{ApiFailure, Probe};
use crate::github::budget::Budgets;
use crate::ports::Notices;

const PROJECT: &str = "proj_test";

/// Every path is a clone of `github.com/a/b`. The list's version is its etag.
#[derive(Default)]
struct Source {
    unauthenticated: AtomicBool,
    rate_limited: AtomicBool,
    version: AtomicUsize,
    issues: Mutex<Vec<GithubIssue>>,
    probes: AtomicUsize,
    lists: AtomicUsize,
}

#[async_trait]
impl IssueSource for Source {
    async fn remote_key(&self, _: &str, _: &str) -> Option<String> {
        Some("github.com/a/b".into())
    }

    async fn availability(
        &self,
        _: CancellationToken,
        _: &str,
        _: &str,
    ) -> Result<(PrAvailability, Option<String>), ApiFailure> {
        let status = match self.unauthenticated.load(SeqCst) {
            true => PrAvailability::Unauthenticated,
            false => PrAvailability::Ready,
        };
        Ok((status, Some("https://github.com/a/b".into())))
    }

    async fn probe(
        &self,
        _: CancellationToken,
        _: &str,
        _: &str,
        etag: Option<String>,
    ) -> Result<Probe, ApiFailure> {
        self.probes.fetch_add(1, SeqCst);
        let mut headers = HeaderMap::new();
        if self.rate_limited.load(SeqCst) {
            headers.insert("retry-after", HeaderValue::from_static("120"));
            return Err(ApiFailure {
                error: Error::workflow(429, "GH_RATE_LIMITED", "Paused."),
                rate_limit: Some(headers),
            });
        }
        let current = self.version.load(SeqCst).to_string();
        Ok(match etag.as_deref() == Some(&current) {
            true => Probe::NotModified { headers },
            false => Probe::Changed {
                etag: Some(current),
                body: json!([]),
                headers,
            },
        })
    }

    async fn open_issues(
        &self,
        _: CancellationToken,
        _: &str,
        _: &str,
    ) -> Result<IssueList, ApiFailure> {
        self.lists.fetch_add(1, SeqCst);
        Ok(IssueList {
            issues: self.issues.lock().expect("issues").clone(),
            viewer: "me".into(),
            truncated: true,
            disabled: false,
        })
    }
}

#[derive(Default)]
struct Events(Mutex<Vec<Value>>);

impl Notices for Events {
    fn publish(&self, kind: &str, data: Value) {
        assert_eq!(kind, "github.issue.changed");
        self.0.lock().expect("events").push(data);
    }

    fn publish_ephemeral(&self, _: &str, _: Value) {
        unreachable!("issue notices are replayed");
    }
}

struct Fixture {
    sync: IssueSync,
    source: Arc<Source>,
    events: Arc<Events>,
    now: Arc<AtomicI64>,
}

fn issue(number: u64, title: &str) -> GithubIssue {
    serde_json::from_value(json!({
        "number": number, "title": title, "url": format!("https://github.com/a/b/issues/{number}"),
        "state": "OPEN", "createdAt": "c", "updatedAt": "u", "commentCount": 0,
    }))
    .expect("an issue")
}

impl Fixture {
    fn new() -> Self {
        let source = Arc::new(Source::default());
        source.set(vec![issue(1, "One"), issue(2, "Two")]);
        let events = Arc::new(Events::default());
        let now = Arc::new(AtomicI64::new(100_000));
        let clock = now.clone();
        let sync = IssueSync::with_clock(
            source.clone(),
            events.clone(),
            Budgets::default(),
            Arc::new(move || clock.load(SeqCst)),
        );
        Self {
            sync,
            source,
            events,
            now,
        }
    }

    /// Lets the clock and the timers move on.
    async fn pass(&self, seconds: u64) {
        for _ in 0..seconds {
            self.now.fetch_add(1_000, SeqCst);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    fn last_event(&self) -> Value {
        let events = self.events.0.lock().expect("events");
        events.last().expect("an event").clone()
    }
}

impl Source {
    fn set(&self, issues: Vec<GithubIssue>) {
        *self.issues.lock().expect("issues") = issues;
        self.version.fetch_add(1, SeqCst);
    }

    fn reads(&self) -> (usize, usize) {
        (self.probes.load(SeqCst), self.lists.load(SeqCst))
    }
}

#[tokio::test(start_paused = true)]
async fn the_views_and_the_suggestions_share_one_read() {
    let f = Fixture::new();
    let first = f.sync.suggested(PROJECT, ".");
    assert!(first.refreshing && first.issues.is_empty());
    assert_eq!(f.sync.snapshot(PROJECT, ".").revision, 0);
    f.sync.watch("client", PROJECT, ".");
    f.sync.snapshot(PROJECT, "worktree");
    f.pass(1).await;
    assert_eq!(f.source.reads(), (1, 1));
    let suggested = f.sync.suggested(PROJECT, ".");
    assert!(suggested.fresh && !suggested.refreshing);
    assert_eq!(suggested.issues, f.sync.snapshot(PROJECT, ".").issues);
    let clone = f.sync.snapshot(PROJECT, "worktree");
    assert_eq!((clone.repo.as_str(), clone.issues.len()), ("worktree", 2));
    assert_eq!(f.source.reads(), (1, 1));
    f.sync.close().await;
}

#[tokio::test(start_paused = true)]
async fn polling_follows_the_watch_and_reads_the_list_only_when_it_changed() {
    let f = Fixture::new();
    f.sync.suggested(PROJECT, ".");
    f.pass(200).await;
    assert_eq!(f.source.reads(), (1, 1));
    f.sync.watch("client", PROJECT, ".");
    f.pass(65).await;
    assert_eq!(f.source.reads(), (3, 1));
    let known = f.sync.snapshot(PROJECT, ".").revision;
    f.source.set(vec![issue(2, "Renamed")]);
    f.pass(60).await;
    assert_eq!(f.source.reads(), (4, 2));
    let event = f.last_event();
    assert_eq!(event["revision"], json!(known + 1));
    assert_eq!(
        (&event["changed"], &event["removed"]),
        (&json!([2]), &json!([1]))
    );
    f.sync.release_owner("client");
    f.pass(200).await;
    assert_eq!(f.source.reads(), (4, 2));
    f.sync.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_created_issue_is_looked_for_soon() {
    let f = Fixture::new();
    f.sync.signal(PROJECT, ".");
    f.pass(5).await;
    assert_eq!(f.source.reads(), (0, 0), "nobody uses the list");
    assert!(f.sync.refresh(PROJECT, ".").await.truncated);
    f.source.set(vec![issue(3, "New")]);
    f.sync.signal(PROJECT, ".");
    f.pass(3).await;
    assert_eq!(f.sync.snapshot(PROJECT, ".").issues[0].number, 3);
    f.sync.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_keeps_the_list_and_stops_reads_until_it_ends() {
    let f = Fixture::new();
    f.sync.watch("client", PROJECT, ".");
    f.pass(1).await;
    f.source.rate_limited.store(true, SeqCst);
    let limited = f.sync.refresh(PROJECT, ".").await;
    assert_eq!(
        (limited.status, limited.issues.len()),
        (Status::RateLimited, 2)
    );
    assert!(limited.retry_at.is_some());
    f.sync.refresh(PROJECT, ".").await;
    f.pass(100).await;
    assert_eq!(f.source.reads(), (2, 1));
    f.source.rate_limited.store(false, SeqCst);
    f.pass(30).await;
    assert_eq!(f.sync.snapshot(PROJECT, ".").status, Status::Fresh);
    f.sync.close().await;
}

#[tokio::test(start_paused = true)]
async fn without_a_sign_in_github_is_not_asked() {
    let f = Fixture::new();
    f.source.unauthenticated.store(true, SeqCst);
    f.sync.watch("client", PROJECT, ".");
    f.pass(200).await;
    let suggested = f.sync.suggested(PROJECT, ".");
    assert!(suggested.unavailable);
    assert_eq!(suggested.failure_code, Some("GH_AUTH_REQUIRED"));
    assert_eq!(f.source.reads(), (0, 0));
    f.source.unauthenticated.store(false, SeqCst);
    assert_eq!(f.sync.refresh(PROJECT, ".").await.status, Status::Fresh);
    f.sync.close().await;
}
