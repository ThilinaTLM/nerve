use std::time::Duration;

use super::*;
use crate::git::test_support::Fixture;

type Log = Arc<Mutex<Vec<&'static str>>>;

async fn step(log: &Log, name: &'static str) -> Result<(), GitError> {
    lock(log).push(name);
    tokio::time::sleep(Duration::from_millis(30)).await;
    lock(log).push("end");
    Ok(())
}

#[tokio::test]
async fn one_repository_and_its_worktrees_share_a_fifo_lane() {
    let fixture = Fixture::new();
    fixture.commit();
    let worktree = fixture.root.join("linked");
    fixture.git(&["worktree", "add", "-q", worktree.to_str().expect("path")]);
    let lanes = GitLanes::default();
    let log: Log = Arc::default();
    let ctx = GitCtx::default();
    let subdirectory = fixture.path.join("sub");
    std::fs::create_dir(&subdirectory).expect("mkdir");
    let run = |cwd: PathBuf, name: &'static str| {
        let (lanes, log, ctx) = (lanes.clone(), log.clone(), ctx.clone());
        tokio::spawn(async move {
            lanes
                .in_lane(&ctx, &cwd, false, async |_| step(&log, name).await)
                .await
        })
    };
    let first = run(fixture.path.clone(), "first");
    tokio::time::sleep(Duration::from_millis(10)).await;
    let second = run(worktree, "second");
    tokio::time::sleep(Duration::from_millis(5)).await;
    let third = run(subdirectory, "third");
    for task in [first, second, third] {
        task.await.expect("task").expect("lane");
    }
    assert_eq!(
        *lock(&log),
        ["first", "end", "second", "end", "third", "end"]
    );
}

#[tokio::test]
async fn re_entry_reuses_the_lane_and_rejects_another_repository() {
    let one = Fixture::new();
    let two = Fixture::new();
    one.commit();
    two.commit();
    let lanes = GitLanes::default();
    let result: Result<(), GitError> = lanes
        .in_lane(&GitCtx::default(), &one.path, true, async |ctx| {
            lanes
                .in_lane(&ctx, &one.path, true, async |_| Ok::<_, GitError>(()))
                .await?;
            lanes
                .in_lane(&ctx, &two.path, false, async |_| Ok::<_, GitError>(()))
                .await
        })
        .await;
    assert_eq!(
        result,
        Err(GitError::Other(
            "Nested Git workflows must use the same repository".to_string()
        ))
    );
}

#[tokio::test]
async fn network_limit_queue_limit_and_cancel() {
    let lanes = GitLanes::with_limits(1, 1);
    let release = Arc::new(tokio::sync::Notify::new());
    let holder = {
        let (lanes, release) = (lanes.clone(), release.clone());
        tokio::spawn(async move {
            lanes
                .with_network_permit(&GitCtx::default(), async |_| {
                    release.notified().await;
                    Ok::<_, GitError>(())
                })
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(20)).await;
    let cancel = CancellationToken::new();
    let waiter = {
        let (lanes, ctx) = (lanes.clone(), GitCtx::new(cancel.clone()));
        tokio::spawn(async move {
            lanes
                .with_network_permit(&ctx, async |_| Ok::<_, GitError>(()))
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(20)).await;
    let full: Result<(), GitError> = lanes
        .with_network_permit(&GitCtx::default(), async |_| Ok(()))
        .await;
    assert_eq!(full, Err(GitError::QueueFull));
    cancel.cancel();
    assert_eq!(waiter.await.expect("task"), Err(GitError::Cancelled));
    release.notify_one();
    holder.await.expect("task").expect("lane");
    // The abandoned waiter left the queue, so the permit is free again.
    let free: Result<(), GitError> = lanes
        .with_network_permit(&GitCtx::default(), async |_| Ok(()))
        .await;
    assert_eq!(free, Ok(()));
}

#[test]
fn identity_reads_only_small_regular_marker_files() {
    let fixture = Fixture::new();
    let broken = fixture.root.join("broken");
    std::fs::create_dir(&broken).expect("mkdir");
    std::fs::write(broken.join(".git"), "not a marker").expect("write");
    assert_eq!(
        canonical_git_identity(&broken),
        Err("Invalid Git directory marker".to_string())
    );
    std::fs::write(broken.join(".git"), "x".repeat(9_000)).expect("write");
    assert!(canonical_git_identity(&broken).is_err());
}
