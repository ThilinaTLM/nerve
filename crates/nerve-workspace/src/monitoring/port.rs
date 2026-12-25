//! The change monitor behind a trait, and its git reads.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_files::monitor::{
    ChangeMonitor, ChangeNotice, GitReadPort, MonitorDiagnostics, MonitorLimits, ScopeSpec,
    ScopeState,
};
use tokio::sync::mpsc;

#[async_trait]
pub trait ChangeSource: Send + Sync {
    async fn sync(&self, spec: ScopeSpec) -> Result<ScopeState, String>;
    async fn request_refresh(&self, scope_id: String) -> Result<u64, String>;
    async fn remove(&self, scope_id: String) -> Result<(), String>;
    async fn diagnostics(&self) -> MonitorDiagnostics;
    async fn close(&self);
}

#[async_trait]
impl ChangeSource for ChangeMonitor {
    async fn sync(&self, spec: ScopeSpec) -> Result<ScopeState, String> {
        ChangeMonitor::sync(self, spec).await
    }
    async fn request_refresh(&self, scope_id: String) -> Result<u64, String> {
        ChangeMonitor::request_refresh(self, scope_id).await
    }
    async fn remove(&self, scope_id: String) -> Result<(), String> {
        ChangeMonitor::remove(self, scope_id).await
    }
    async fn diagnostics(&self) -> MonitorDiagnostics {
        ChangeMonitor::diagnostics(self).await
    }
    async fn close(&self) {
        ChangeMonitor::close(self).await;
    }
}

pub type OpenedSource = (Arc<dyn ChangeSource>, mpsc::UnboundedReceiver<ChangeNotice>);

/// Creates the monitor on the first demand.
pub type SourceFactory = Box<dyn Fn() -> Result<OpenedSource, String> + Send + Sync>;

fn git_directory(repository: &Path) -> Result<std::path::PathBuf, String> {
    nerve_git::monitor_port::directory(repository)
}

fn git_fingerprint(repository: &Path) -> Result<u64, String> {
    nerve_git::monitor_port::fingerprint(repository)
}

/// The operating system's monitor, reading git through `nerve_git`.
pub fn native_source() -> SourceFactory {
    Box::new(|| {
        let reads = GitReadPort {
            directory: git_directory,
            fingerprint: git_fingerprint,
        };
        let (monitor, notices) = ChangeMonitor::new(MonitorLimits::default(), reads)?;
        Ok((Arc::new(monitor) as Arc<dyn ChangeSource>, notices))
    })
}
