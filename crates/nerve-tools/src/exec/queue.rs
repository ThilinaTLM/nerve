use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use tokio_util::sync::CancellationToken;

use crate::ToolError;

type Locks = Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>;

/// Changes to one file run one after another, in the order they arrived. A change is one
/// blocking job; once it has started, it finishes. Cloning shares the queue.
#[derive(Clone, Default)]
pub struct FileQueue {
    locks: Locks,
}

/// Paths that may name the same file share a queue: Windows and macOS ignore case.
fn key(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/").to_lowercase()
    } else if cfg!(target_os = "macos") {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

impl FileQueue {
    pub async fn run<T: Send + 'static>(
        &self,
        path: &Path,
        cancel: &CancellationToken,
        job: impl FnOnce() -> Result<T, ToolError> + Send + 'static,
    ) -> Result<T, ToolError> {
        let key = key(path);
        let lock = self.entry(&key);
        let guard = tokio::select! {
            biased;
            () = cancel.cancelled() => Err(ToolError::cancelled()),
            guard = lock.clone().lock_owned() => Ok(guard),
        };
        let outcome = match guard {
            Ok(guard) => {
                let cancel = cancel.clone();
                // The guard moves into the job: dropping this future leaves it locked.
                let task = tokio::task::spawn_blocking(move || {
                    let _guard = guard;
                    if cancel.is_cancelled() {
                        return Err(ToolError::cancelled());
                    }
                    job()
                });
                task.await
                    .unwrap_or_else(|error| Err(ToolError::message(error.to_string())))
            }
            Err(cancelled) => Err(cancelled),
        };
        drop(lock);
        self.release(&key);
        outcome
    }

    fn entry(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        locks.entry(key.to_owned()).or_default().clone()
    }

    /// Forgets the lock of an idle file.
    fn release(&self, key: &str) {
        let mut locks = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        if locks
            .get(key)
            .is_some_and(|lock| Arc::strong_count(lock) == 1)
        {
            locks.remove(key);
        }
    }
}
