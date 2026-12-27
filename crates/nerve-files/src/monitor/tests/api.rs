use std::path::{Path, PathBuf};
use std::time::Duration;

use super::*;
use crate::monitor::ScopeKind;
use crate::test_support::tempdir;

fn no_git() -> GitReadPort {
    fn directory(_: &Path) -> Result<PathBuf, String> {
        Err("no repository".into())
    }
    fn fingerprint(_: &Path) -> Result<u64, String> {
        Err("no repository".into())
    }
    GitReadPort {
        directory,
        fingerprint,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reports_changes_and_closes() {
    let root = tempdir("monitor-api");
    let (monitor, mut notices) =
        ChangeMonitor::new(MonitorLimits::default(), no_git()).expect("monitor");
    let state = monitor
        .sync(ScopeSpec {
            id: "tree".into(),
            kind: ScopeKind::Tree { root: root.clone() },
            paths: Vec::new(),
            poll_interval: DEFAULT_POLL_INTERVAL,
        })
        .await
        .expect("sync");
    assert!(!state.degraded);
    std::fs::write(root.join("new.txt"), "x").expect("write");
    let notice = tokio::time::timeout(Duration::from_secs(10), notices.recv())
        .await
        .expect("in time")
        .expect("notice");
    assert_eq!(notice.scope_id, "tree");
    assert!(notice.paths.iter().any(|path| path.ends_with("new.txt")));
    monitor.close().await;
    assert!(monitor.request_refresh("tree".into()).await.is_err());
}
