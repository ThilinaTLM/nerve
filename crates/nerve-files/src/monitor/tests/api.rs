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

/// Only a recursive watch reports writes below an ignored folder.
#[cfg(any(windows, target_os = "macos"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_git_scope_skips_ignored_writes() {
    let root = tempdir("monitor-git-ignored");
    std::fs::create_dir_all(root.join(".git")).expect("git dir");
    std::fs::create_dir_all(root.join("target")).expect("target");
    std::fs::write(root.join(".gitignore"), "target/\n").expect("rules");
    let reads = GitReadPort {
        directory: |root| Ok(root.join(".git")),
        fingerprint: |_| Ok(1),
    };
    let (monitor, mut notices) =
        ChangeMonitor::new(MonitorLimits::default(), reads).expect("monitor");
    for (id, kind) in [
        ("tree", ScopeKind::Tree { root: root.clone() }),
        (
            "git",
            ScopeKind::Git {
                repository: root.clone(),
            },
        ),
    ] {
        let spec = ScopeSpec {
            id: id.into(),
            kind,
            paths: Vec::new(),
            // A tree poll notifies by itself.
            poll_interval: Duration::from_secs(3600),
        };
        monitor.sync(spec).await.expect("sync");
    }
    // Events of the setup may still arrive.
    while tokio::time::timeout(Duration::from_secs(2), notices.recv())
        .await
        .is_ok()
    {}
    std::fs::write(root.join("target/out"), "x").expect("write");
    let quiet = tokio::time::timeout(Duration::from_secs(3), notices.recv()).await;
    assert!(quiet.is_err(), "{quiet:?}");
    std::fs::write(root.join("new.txt"), "x").expect("write");
    let notice = tokio::time::timeout(Duration::from_secs(10), notices.recv())
        .await
        .expect("in time")
        .expect("notice");
    assert!(notice.paths.iter().any(|path| path.ends_with("new.txt")));
    monitor.close().await;
}
