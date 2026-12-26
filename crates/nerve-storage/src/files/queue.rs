//! One FIFO queue per path: mutations of a path run one at a time, in call order.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

type Lock = Arc<AsyncMutex<()>>;

static QUEUES: LazyLock<Mutex<HashMap<PathBuf, Lock>>> = LazyLock::new(Mutex::default);

/// The path as one queue key and write target: absolute, without `.` and `..`.
pub(super) fn resolve(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    crate::paths::normalize(&absolute)
}

struct Turn {
    path: PathBuf,
    guard: Option<OwnedMutexGuard<()>>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut queues = QUEUES.lock().unwrap_or_else(PoisonError::into_inner);
        let lock = self
            .guard
            .as_ref()
            .map(|guard| Arc::clone(OwnedMutexGuard::mutex(guard)));
        self.guard = None;
        // Only the map and this function hold it: nobody waits.
        if lock.is_some_and(|lock| Arc::strong_count(&lock) == 2) {
            queues.remove(&self.path);
        }
    }
}

/// Takes a place in the queue now; the future resolves when it is this caller's turn.
fn reserve(path: &Path) -> impl Future<Output = Turn> + Send + 'static + use<> {
    let path = resolve(path);
    let lock = Arc::clone(
        QUEUES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(path.clone())
            .or_default(),
    );
    // The first poll is what takes the place. Tokio's budget must not skip it.
    let mut waiting = Box::pin(tokio::task::coop::unconstrained(lock.lock_owned()));
    let ready = match Pin::new(&mut waiting).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(guard) => Some(guard),
        Poll::Pending => None,
    };
    async move {
        let guard = match ready {
            Some(guard) => guard,
            None => waiting.await,
        };
        Turn {
            path,
            guard: Some(guard),
        }
    }
}

/// Runs `work` when every earlier mutation of `path` is done. The place in the queue is
/// taken at the call. A failure does not block the next one.
pub fn with_path_lock<W: Future + Send>(
    path: &Path,
    work: W,
) -> impl Future<Output = W::Output> + Send + use<W> {
    let turn = reserve(path);
    async move {
        let _turn = turn.await;
        work.await
    }
}

/// Queues blocking file work at the call. It runs even if the returned future is dropped.
pub(super) fn spawn_blocking_in_turn<
    T: Send + 'static,
    W: FnOnce(&Path) -> io::Result<T> + Send + 'static,
>(
    path: &Path,
    work: W,
) -> impl Future<Output = io::Result<T>> + Send + 'static + use<T, W> {
    let resolved = resolve(path);
    let turn = reserve(path);
    let task = tokio::spawn(async move {
        let turn = turn.await;
        tokio::task::spawn_blocking(move || {
            let _turn = turn;
            work(&resolved)
        })
        .await
    });
    async move {
        match task.await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) | Err(error) => Err(io::Error::other(error)),
        }
    }
}
