use std::process::Command;
use std::sync::Mutex;

use super::*;

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=a", "-c", "user.email=a@example.invalid"])
        .args(["-c", "commit.gpgSign=false", "-c", "core.hooksPath=none"])
        .args(args)
        .status()
        .expect("git");
    assert!(status.success());
}

fn repository(dir: &Path) {
    std::fs::create_dir_all(dir).expect("mkdir");
    git(dir, &["init", "-q", "--initial-branch=main"]);
    std::fs::write(dir.join("a.txt"), "a\n").expect("write");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "first"]);
}

fn reads(observer: Option<ReadObserver>) -> GitReads {
    let launch = ReaderLaunch {
        program: "false".to_string(),
        args: Vec::new(),
    };
    GitReads::new(GitLanes::default(), launch, observer)
}

#[tokio::test]
async fn project_reads_batch_repositories_and_isolate_failures() {
    let root = tempfile::tempdir().expect("temp");
    for name in ["one", "two", "three"] {
        repository(&root.path().join(name));
    }
    std::fs::write(root.path().join("two/new.txt"), "n").expect("write");
    let reads = reads(None);
    let ctx = GitCtx::default();
    let mut found = reads
        .discover_project(&ctx, root.path())
        .await
        .expect("discovery")
        .repositories;
    found.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    // Gone between discovery and the read.
    std::fs::remove_dir_all(root.path().join("three")).expect("remove");
    let results = reads
        .project_snapshots(&ctx, found, false)
        .await
        .expect("snapshots");
    let names: Vec<&str> = results
        .iter()
        .map(|result| result.repository.relative_path.as_str())
        .collect();
    assert_eq!(names, ["one", "three", "two"]);
    let two = results[2].snapshot.as_ref().expect("two");
    assert_eq!(two.counts.untracked, 1);
    assert_eq!(two.status.files[0].path, "new.txt");
    assert!(!two.status.files[0].staged);
    let gone = results[1].snapshot.as_ref().expect_err("three");
    assert_eq!(gone.message, "Repository could not be read.");
    reads.close().await;
    let closed = reads.discover_project(&ctx, root.path()).await;
    assert!(closed.is_err_and(|error| error.message == "Git read backend is closed"));
}

#[tokio::test]
async fn detailed_snapshot_reads_metadata_and_status_and_is_observed() {
    let root = tempfile::tempdir().expect("temp");
    let dir = root.path().join("repo");
    repository(&dir);
    std::fs::write(dir.join("a.txt"), "changed\n").expect("write");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let observed = Arc::clone(&seen);
    let reads = reads(Some(Arc::new(move |observation: ReadObservation| {
        observed
            .lock()
            .expect("lock")
            .push((observation.operation, observation.succeeded));
    })));
    let ctx = GitCtx::default();
    let snapshot = reads.snapshot(&ctx, &dir, false).await.expect("snapshot");
    assert_eq!(snapshot.metadata.branch.head.as_deref(), Some("main"));
    assert_eq!(snapshot.metadata.recent_commits[0].subject, "first");
    assert_eq!(snapshot.files[0].worktree, "M");
    assert!(!reads.is_repository(&ctx, root.path()).await.expect("info"));
    let cancel = CancellationToken::new();
    cancel.cancel();
    let cancelled = reads
        .status_snapshot(&GitCtx::new(cancel), &dir, false)
        .await;
    assert!(cancelled.is_err_and(|error| error.category == ErrorKind::Cancelled));
    assert_eq!(
        *seen.lock().expect("lock"),
        [
            ("snapshot", true),
            ("repository-info", false),
            ("status-snapshot", false)
        ]
    );
}

#[test]
fn relative_dates_use_whole_units() {
    for (age, text) in [
        (-5, "0s ago"),
        (90, "1m ago"),
        (7_200, "2h ago"),
        (40 * 86_400, "1mo ago"),
        (400 * 86_400, "1y ago"),
    ] {
        assert_eq!(relative_date(1_000_000_000 - age, 1_000_000_000), text);
    }
}

/// Handlers spawn these reads.
#[test]
fn reads_can_be_spawned() {
    fn send<T: Send>(_: &T) {}
    let reads = reads(None);
    let ctx = GitCtx::default();
    let dir = Path::new(".");
    send(&reads.discover_project(&ctx, dir));
    send(&reads.project_snapshots(&ctx, Vec::new(), false));
    send(&reads.snapshot(&ctx, dir, false));
    send(&reads.status_snapshot(&ctx, dir, false));
    send(&reads.metadata(&ctx, dir, MetadataOptions::default()));
}
