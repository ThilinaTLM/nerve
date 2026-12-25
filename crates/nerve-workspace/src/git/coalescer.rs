//! Concurrent reads of one repository share one read; an invalidation marks it
//! stale or supersedes it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use nerve_git::cli::GitError;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::Error;

const LIMIT: usize = 128;

type Reading<T> = Shared<BoxFuture<'static, Result<Arc<T>, Error>>>;

struct Read<T> {
    id: u64,
    stale: Arc<AtomicBool>,
    cancel: CancellationToken,
    value: Reading<T>,
}

type Key = (String, PathBuf);

pub struct Coalescer<T> {
    reads: Arc<Mutex<HashMap<Key, Read<T>>>>,
    next: AtomicU64,
    closed: AtomicBool,
    tasks: TaskTracker,
    mark_stale: fn(&mut T),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl<T: Send + Sync + 'static> Coalescer<T> {
    /// `mark_stale` is applied to a result read across an invalidation.
    pub fn new(mark_stale: fn(&mut T)) -> Self {
        Self {
            reads: Arc::default(),
            next: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            tasks: TaskTracker::new(),
            mark_stale,
        }
    }

    /// Joins the running read of `cwd`, or starts `start` with a token that a
    /// superseding invalidation cancels.
    pub async fn read(
        &self,
        project_id: &str,
        cwd: PathBuf,
        start: impl Fn(CancellationToken) -> BoxFuture<'static, Result<T, Error>>,
    ) -> Result<Arc<T>, Error> {
        let key = (project_id.to_string(), cwd);
        loop {
            if self.closed.load(Ordering::Acquire) {
                return Err(GitError::Other("Git reads are closed".to_string()).into());
            }
            let (value, superseded) = {
                let mut reads = lock(&self.reads);
                match reads.get(&key) {
                    Some(read) => (read.value.clone(), read.cancel.is_cancelled()),
                    None => {
                        if reads.len() >= LIMIT {
                            return Err(GitError::QueueFull.into());
                        }
                        let read = self.start(key.clone(), &start);
                        let value = read.value.clone();
                        reads.insert(key.clone(), read);
                        (value, false)
                    }
                }
            };
            if !superseded {
                return value.await;
            }
            let _ = value.await;
        }
    }

    fn start(
        &self,
        key: Key,
        start: &impl Fn(CancellationToken) -> BoxFuture<'static, Result<T, Error>>,
    ) -> Read<T> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let stale = Arc::new(AtomicBool::new(false));
        let cancel = CancellationToken::new();
        let (work, mark, seen) = (start(cancel.clone()), self.mark_stale, Arc::clone(&stale));
        let reads = Arc::clone(&self.reads);
        // The caller holds the lock until the entry is in, so the removal below
        // cannot come first.
        let task = self.tasks.spawn(async move {
            let result = work.await.map(|mut value| {
                if seen.load(Ordering::Acquire) {
                    mark(&mut value);
                }
                Arc::new(value)
            });
            let mut reads = lock(&reads);
            if reads.get(&key).is_some_and(|read| read.id == id) {
                reads.remove(&key);
            }
            result
        });
        let value = task
            .map(|joined| {
                joined.unwrap_or_else(|error| Err(GitError::Other(error.to_string()).into()))
            })
            .boxed()
            .shared();
        Read {
            id,
            stale,
            cancel,
            value,
        }
    }

    /// With `cwd` only that repository's reads are affected.
    pub fn invalidate(&self, project_id: &str, uncertain: bool, cwd: Option<&Path>) {
        for ((project, path), read) in lock(&self.reads).iter() {
            if project != project_id || cwd.is_some_and(|cwd| cwd != path) {
                continue;
            }
            read.stale.store(true, Ordering::Release);
            if !uncertain {
                read.cancel.cancel();
            }
        }
    }

    pub async fn close(&self) {
        self.closed.store(true, Ordering::Release);
        for read in lock(&self.reads).values() {
            read.cancel.cancel();
        }
        self.tasks.close();
        self.tasks.wait().await;
    }
}

#[cfg(test)]
#[path = "tests/coalescer.rs"]
mod tests;
