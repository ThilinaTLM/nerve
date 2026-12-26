//! The async view of the monitor thread: commands run on blocking threads and
//! notices arrive on a channel. Callbacks never run on the monitor thread.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

use super::{
    ChangeNotice, GitReadPort, Monitor, MonitorDiagnostics, MonitorLimits, ScopeSpec, ScopeState,
};

/// The safety poll of a scope that names none.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(20);

#[derive(Clone)]
pub struct ChangeMonitor {
    monitor: Arc<Monitor>,
}

impl ChangeMonitor {
    pub fn new(
        limits: MonitorLimits,
        git_reads: GitReadPort,
    ) -> Result<(Self, mpsc::UnboundedReceiver<ChangeNotice>), String> {
        let (notices, receiver) = mpsc::unbounded_channel();
        let monitor = Monitor::new(
            limits,
            Arc::new(move |notice| {
                let _ = notices.send(notice);
            }),
            git_reads,
        )?;
        Ok((
            Self {
                monitor: Arc::new(monitor),
            },
            receiver,
        ))
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Monitor) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let monitor = Arc::clone(&self.monitor);
        tokio::task::spawn_blocking(move || work(&monitor))
            .await
            .map_err(|error| error.to_string())?
    }

    /// Creates or replaces one scope.
    pub async fn sync(&self, spec: ScopeSpec) -> Result<ScopeState, String> {
        self.run(move |monitor| monitor.sync(spec)).await
    }

    /// Asks for a notice requiring a full refresh and returns its generation.
    pub async fn request_refresh(&self, scope_id: String) -> Result<u64, String> {
        self.run(move |monitor| monitor.refresh(scope_id)).await
    }

    pub async fn remove(&self, scope_id: String) -> Result<(), String> {
        self.run(move |monitor| monitor.remove(scope_id)).await
    }

    pub async fn diagnostics(&self) -> MonitorDiagnostics {
        self.run(|monitor| Ok(monitor.diagnostics()))
            .await
            .unwrap_or_default()
    }

    /// Stops the thread and releases every watch. Later commands fail.
    pub async fn close(&self) {
        let _ = self
            .run(|monitor| {
                monitor.close();
                Ok(())
            })
            .await;
    }
}

#[cfg(test)]
#[path = "tests/api.rs"]
mod tests;
