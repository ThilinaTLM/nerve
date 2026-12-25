//! The slowly changing facts of a repository (refs, remotes, stashes), shared by
//! concurrent reads and kept for a short time.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use nerve_git::cli::GitError;
use nerve_git::git::MetadataOptions;
use nerve_git::lanes::GitCtx;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::Error;
use super::paths;
use super::read::{GitReads, Metadata};
use super::refs::RefSnapshot;
use crate::github::parsers::{GithubRepositoryRef, parse_github_repository_remote};

const LIMIT: usize = 128;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteState {
    pub has_remote: bool,
    pub github_repository: Option<GithubRepositoryRef>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct StableMetadata {
    pub refs: RefSnapshot,
    pub base_branch: String,
    pub comparison_base_ref: String,
    pub stash_count: u64,
    pub remote_state: RemoteState,
}

pub fn remote_state(metadata: &Metadata) -> RemoteState {
    let mut lines = Vec::new();
    for remote in &metadata.remotes {
        for (url, kind) in [(&remote.fetch_url, "fetch"), (&remote.push_url, "push")] {
            if let Some(url) = url.as_deref().filter(|url| !url.is_empty()) {
                lines.push(format!("{}\t{url} ({kind})", remote.name));
            }
        }
    }
    RemoteState {
        has_remote: !lines.is_empty(),
        github_repository: parse_github_repository_remote(&lines.join("\n")),
    }
}

pub fn stable_metadata(metadata: &Metadata) -> StableMetadata {
    let refs = RefSnapshot::new(&metadata.refs, metadata.branch.head.as_deref());
    let base_branch = refs.base_branch();
    StableMetadata {
        comparison_base_ref: refs.comparison_base_ref(&base_branch),
        base_branch,
        refs,
        stash_count: metadata.stashes.len() as u64,
        remote_state: remote_state(metadata),
    }
}

type Loading = Shared<BoxFuture<'static, Result<Arc<StableMetadata>, Error>>>;

struct Entry {
    key: String,
    cancel: CancellationToken,
    /// `None` while loading.
    expires: Arc<Mutex<Option<Instant>>>,
    value: Loading,
}

#[derive(Default)]
struct State {
    entries: VecDeque<Entry>,
    closed: bool,
}

pub struct MetadataCache {
    reads: GitReads,
    ttl: Duration,
    state: Mutex<State>,
    loads: TaskTracker,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

async fn load(
    reads: &GitReads,
    ctx: &GitCtx,
    repo_dir: &Path,
) -> Result<Arc<StableMetadata>, Error> {
    let options = MetadataOptions {
        // The summary reports how many stashes there are.
        stash_limit: 1000,
        ..MetadataOptions::default()
    };
    let metadata = reads.metadata(ctx, repo_dir, options).await?;
    Ok(Arc::new(stable_metadata(&metadata)))
}

impl MetadataCache {
    pub fn new(reads: GitReads, ttl: Duration) -> Self {
        Self {
            reads,
            ttl,
            state: Mutex::default(),
            loads: TaskTracker::new(),
        }
    }

    pub async fn get(&self, ctx: &GitCtx, repo_dir: &Path) -> Result<Arc<StableMetadata>, Error> {
        if lock(&self.state).closed {
            return Err(GitError::Other("Git metadata reads are closed".to_string()).into());
        }
        // A workflow owns its lane: it must not wait for a load queued behind it.
        if ctx.holds_lane() {
            return load(&self.reads, ctx, repo_dir).await;
        }
        loop {
            let (cancel, value) = self.shared(repo_dir)?;
            let result = value.await;
            // Superseded by an invalidation: follow the next generation.
            if cancel.is_cancelled() && !lock(&self.state).closed {
                continue;
            }
            return result;
        }
    }

    fn shared(&self, repo_dir: &Path) -> Result<(CancellationToken, Loading), Error> {
        let key = paths::key(repo_dir).ok_or_else(|| {
            let message = "Git lane requires an absolute repository path";
            Error::from(GitError::Other(message.to_string()))
        })?;
        let mut state = lock(&self.state);
        if let Some(index) = state.entries.iter().position(|entry| entry.key == key) {
            let entry = &state.entries[index];
            if lock(&entry.expires).is_none_or(|expires| expires > Instant::now()) {
                return Ok((entry.cancel.clone(), entry.value.clone()));
            }
            state.entries.remove(index);
        }
        if state.entries.len() >= LIMIT
            && let Some(oldest) = state.entries.pop_front()
        {
            oldest.cancel.cancel();
        }
        let cancel = CancellationToken::new();
        let expires = Arc::new(Mutex::new(None));
        let (reads, ttl, path) = (self.reads.clone(), self.ttl, repo_dir.to_path_buf());
        let (ctx, expiry) = (GitCtx::new(cancel.clone()), Arc::clone(&expires));
        let task = self.loads.spawn(async move {
            let result = load(&reads, &ctx, &path).await;
            // A failed load is not kept.
            let now = Instant::now();
            *lock(&expiry) = Some(if result.is_ok() { now + ttl } else { now });
            result
        });
        let value = task
            .map(|joined| {
                joined.unwrap_or_else(|error| Err(GitError::Other(error.to_string()).into()))
            })
            .boxed()
            .shared();
        state.entries.push_back(Entry {
            key,
            cancel: cancel.clone(),
            expires,
            value: value.clone(),
        });
        Ok((cancel, value))
    }

    fn remove(&self, matches: impl Fn(&str) -> bool) {
        lock(&self.state).entries.retain(|entry| {
            let remove = matches(&entry.key);
            if remove {
                entry.cancel.cancel();
            }
            !remove
        });
    }

    pub fn invalidate(&self, repo_dir: &Path) {
        if let Some(key) = paths::key(repo_dir) {
            self.remove(|entry| entry == key);
        }
    }

    pub fn invalidate_within(&self, root: &Path) {
        let Some(key) = paths::key(root) else { return };
        let prefix = format!("{}/", key.trim_end_matches('/'));
        self.remove(|entry| entry == key || entry.starts_with(&prefix));
    }

    pub async fn close(&self) {
        lock(&self.state).closed = true;
        self.remove(|_| true);
        self.loads.close();
        self.loads.wait().await;
    }
}
