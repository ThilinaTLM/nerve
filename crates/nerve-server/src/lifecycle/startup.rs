//! The storage phase and the mount. A storage failure is recoverable: the user
//! retries or rolls back through the boot app. A mount failure is fatal.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::future::BoxFuture;
use nerve_contracts::{
    ServerLifecycle, ServerLifecycleFailure, ServerLifecycleProgress, ServerLifecycleState,
};

use super::Lifecycle;

const ROLLED_BACK: &str = "Your data was restored for the previous Nerve version. Quit Nerve and reinstall the previous version to keep using it.";

pub type Progress = Arc<dyn Fn(ServerLifecycleProgress) + Send + Sync>;

/// What the sequence drives.
pub trait Phases: Send + Sync + 'static {
    type Storage: Send + 'static;

    /// Migrations, secrets and the database. `discard` are failed units the
    /// user gives up.
    fn storage(
        &self,
        discard: Vec<String>,
        progress: Progress,
    ) -> BoxFuture<'_, Result<Self::Storage, ServerLifecycleFailure>>;

    /// Builds the services and attaches the full router.
    fn mount(&self, storage: Self::Storage) -> BoxFuture<'_, anyhow::Result<()>>;

    /// Restores the data of the previous version.
    fn rollback(&self) -> BoxFuture<'_, Result<(), String>>;

    /// A mount failed: the server is half built and must stop.
    fn fatal(&self, error: anyhow::Error);
}

/// What the lifecycle routes can ask for.
pub trait Controls: Send + Sync {
    fn lifecycle(&self) -> &Lifecycle;
    /// Starts a retry; `None` when the lifecycle is not retryable.
    fn retry(self: Arc<Self>, discard: Vec<String>) -> Option<ServerLifecycle>;
    /// Starts a rollback; `None` when none is available.
    fn rollback(self: Arc<Self>) -> Option<ServerLifecycle>;
}

pub struct Startup<P: Phases> {
    lifecycle: Arc<Lifecycle>,
    phases: P,
    running: AtomicBool,
}

impl<P: Phases> Startup<P> {
    pub fn new(lifecycle: Arc<Lifecycle>, phases: P) -> Arc<Self> {
        Arc::new(Startup {
            lifecycle,
            phases,
            running: AtomicBool::new(false),
        })
    }

    pub fn phases(&self) -> &P {
        &self.phases
    }

    /// The first run. Returns when the lifecycle is `ready` or `failed`.
    pub async fn start(&self) {
        if self.claim() {
            self.run(Vec::new()).await;
        }
    }

    fn claim(&self) -> bool {
        !self.running.swap(true, Ordering::SeqCst)
    }

    async fn run(&self, discard: Vec<String>) {
        self.lifecycle.starting();
        let lifecycle = self.lifecycle.clone();
        let progress: Progress = Arc::new(move |progress| lifecycle.upgrading(progress));
        match self.phases.storage(discard, progress).await {
            Err(failure) => {
                tracing::error!(code = %failure.code, "storage startup failed: {}", failure.message);
                self.lifecycle.failed(failure);
            }
            Ok(storage) => match self.phases.mount(storage).await {
                Ok(()) => self.lifecycle.ready(),
                Err(error) => {
                    self.lifecycle.failed(ServerLifecycleFailure {
                        code: "STARTUP_FAILED".to_owned(),
                        message: format!("{error:#}"),
                        step: None,
                        phase: None,
                        report_path: None,
                        retryable: false,
                        discardable: None,
                        rollback_available: None,
                    });
                    self.phases.fatal(error);
                }
            },
        }
        self.running.store(false, Ordering::SeqCst);
    }

    async fn restore(&self, failure: ServerLifecycleFailure) {
        match self.phases.rollback().await {
            Ok(()) => self.lifecycle.failed(ServerLifecycleFailure {
                code: "MIGRATION_ROLLED_BACK".to_owned(),
                message: ROLLED_BACK.to_owned(),
                step: failure.step,
                phase: None,
                report_path: None,
                retryable: false,
                discardable: None,
                rollback_available: None,
            }),
            Err(error) => self.lifecycle.failed(ServerLifecycleFailure {
                message: format!("Rollback failed: {error}"),
                ..failure
            }),
        }
        self.running.store(false, Ordering::SeqCst);
    }
}

impl<P: Phases> Controls for Startup<P> {
    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn retry(self: Arc<Self>, discard: Vec<String>) -> Option<ServerLifecycle> {
        if !self.claim() {
            return None;
        }
        let current = self.lifecycle.get();
        let retryable = current.state == ServerLifecycleState::Failed
            && current.failure.is_some_and(|failure| failure.retryable);
        if !retryable {
            self.running.store(false, Ordering::SeqCst);
            return None;
        }
        // Reported before the reply, so a second request sees it.
        self.lifecycle.starting();
        let reply = self.lifecycle.get();
        tokio::spawn(async move { self.run(discard).await });
        Some(reply)
    }

    fn rollback(self: Arc<Self>) -> Option<ServerLifecycle> {
        if !self.claim() {
            return None;
        }
        let failure = self
            .lifecycle
            .get()
            .failure
            .filter(|failure| failure.rollback_available == Some(true));
        let Some(failure) = failure else {
            self.running.store(false, Ordering::SeqCst);
            return None;
        };
        self.lifecycle.upgrading(ServerLifecycleProgress {
            step: failure
                .step
                .clone()
                .unwrap_or_else(|| "rollback".to_owned()),
            label: "Restoring your previous data".to_owned(),
            done: None,
            total: None,
        });
        let reply = self.lifecycle.get();
        tokio::spawn(async move { self.restore(failure).await });
        Some(reply)
    }
}

#[cfg(test)]
#[path = "tests/startup.rs"]
mod tests;
