use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures::future::{BoxFuture, FutureExt};
use nerve_contracts::{GitOperationBulkStartParams, GitOperationBulkStartParamsKind as BulkKind};
use nerve_git::cli::GitError;
use nerve_git::lanes::{GitCtx, GitLanes};
use tokio::sync::Semaphore;

use super::*;
use crate::git::tests_support::Recorder;

type Run = Box<dyn Fn(GitCtx, Operation) -> BoxFuture<'static, Result<(), Error>> + Send + Sync>;

struct Fake {
    root: PathBuf,
    lanes: GitLanes,
    run: Run,
    calls: Mutex<Vec<(Operation, Option<String>)>>,
}

#[async_trait]
impl OperationRepositories for Fake {
    fn lanes(&self) -> &GitLanes {
        &self.lanes
    }
    fn project_name(&self, _: &str) -> Result<String, Error> {
        Ok("Synthetic project".to_owned())
    }
    async fn resolve_repo_dir(&self, _: &str, repo: &str) -> Result<PathBuf, Error> {
        if repo.starts_with("..") {
            return Err(Error::workflow(400, "GIT_REPO_OUT_OF_SCOPE", "outside"));
        }
        Ok(self.root.join(repo))
    }
    async fn primary_worktree_repos(&self, _: &str, repos: Vec<String>) -> Vec<String> {
        repos.into_iter().filter(|repo| repo != "linked").collect()
    }
    async fn run(&self, ctx: &GitCtx, operation: &Operation) -> Result<(), Error> {
        assert!(ctx.holds_lane() && ctx.deadline.is_some());
        self.calls
            .lock()
            .expect("calls")
            .push((operation.clone(), ctx.activity_id.clone()));
        (self.run)(ctx.clone(), operation.clone()).await
    }
    async fn close_remote_caches(&self) {}
}

struct Fixture {
    _root: tempfile::TempDir,
    git: Arc<Fake>,
    service: GitOperations,
    log: Recorder,
}

fn fixture(deadline: Option<Duration>, run: Run) -> Fixture {
    let root = tempfile::tempdir().expect("temp dir");
    for repo in ["a", "b", "c", "linked"] {
        std::fs::create_dir_all(root.path().join(repo).join(".git")).expect("repository");
    }
    let git = Arc::new(Fake {
        root: root.path().to_path_buf(),
        lanes: GitLanes::with_limits(2, 64),
        run,
        calls: Mutex::default(),
    });
    let log = Recorder::default();
    let service = GitOperations::new(git.clone(), Arc::new(log.clone()), deadline);
    Fixture {
        _root: root,
        git,
        service,
        log,
    }
}

fn succeed() -> Run {
    Box::new(|_, _| async { Ok(()) }.boxed())
}

/// Waits for a cancel, then for a permit of `release`, and fails as cancelled.
fn block(release: Arc<Semaphore>) -> Run {
    Box::new(move |ctx, _| {
        let release = release.clone();
        async move {
            ctx.cancel.cancelled().await;
            release.acquire().await.expect("open").forget();
            Err(GitError::Cancelled.into())
        }
        .boxed()
    })
}

fn bulk(repos: &[&str], kind: BulkKind) -> GitOperationBulkStartParams {
    GitOperationBulkStartParams {
        project_id: "proj_p".to_owned(),
        repos: repos.iter().map(|repo| (*repo).to_owned()).collect(),
        kind,
    }
}

fn fetch(repo: &str) -> Operation {
    Operation {
        project_id: "proj_p".to_owned(),
        repo: repo.to_owned(),
        kind: OperationKind::Fetch,
    }
}

async fn until(condition: impl Fn() -> bool) {
    for _ in 0..2000 {
        if condition() {
            return;
        }
        sleep(Duration::from_millis(2)).await;
    }
    panic!("condition never held");
}

fn finished(log: &Recorder, id: &str, status: &str) -> impl Fn() -> bool {
    let (log, id, status) = (log.clone(), id.to_owned(), status.to_owned());
    move || log.get(&id).status == status
}

#[tokio::test]
async fn bulk_switch_base_runs_each_primary_checkout_once_under_its_child() {
    let f = fixture(None, succeed());
    let started = f
        .service
        .start_bulk_request(bulk(
            &["a", "linked", "b", "a"],
            BulkKind::SwitchBaseAndPull,
        ))
        .await
        .expect("started");
    until(finished(&f.log, &started.operation_id, "succeeded")).await;
    let mut calls = f.git.calls.lock().expect("calls").clone();
    calls.sort_by(|a, b| a.0.repo.cmp(&b.0.repo));
    assert_eq!(calls.len(), 2);
    for (operation, activity) in &calls {
        assert_eq!(
            operation.kind,
            OperationKind::SwitchBaseAndPull { base_branch: None }
        );
        let id = activity.as_ref().expect("activity");
        assert!(started.child_operation_ids.contains(id));
        assert_eq!(f.log.get(id).parent.as_ref(), Some(&started.operation_id));
    }
    assert!(f.log.all().iter().all(|entry| entry.terminals == 1));
    let parent = f.log.get(&started.operation_id);
    assert_eq!(parent.kind, "git.switchBaseAndPull.all");
    assert_eq!(parent.title, "Switch to base and pull all repositories");
    assert_eq!(calls[0].0.title(), "Switch to base and pull · a");

    let only_linked = f
        .service
        .start_bulk_request(bulk(&["linked"], BulkKind::SwitchBaseAndPull))
        .await;
    assert_eq!(
        only_linked.expect_err("refused").message,
        "Only primary worktrees can be switched to base"
    );
}

#[tokio::test]
async fn bulk_children_fail_independently_and_reveal_nothing() {
    let f = fixture(
        None,
        Box::new(|_, operation| {
            async move {
                if operation.repo == "b" {
                    return Err(GitError::Other("https://token:secret@remote".into()).into());
                }
                Ok(())
            }
            .boxed()
        }),
    );
    let started = f
        .service
        .start_bulk(bulk(&["a", "b"], BulkKind::Pull))
        .await
        .expect("started");
    until(finished(&f.log, &started.operation_id, "failed")).await;
    let children: Vec<_> = started
        .child_operation_ids
        .iter()
        .map(|id| f.log.get(id))
        .collect();
    assert_eq!(children[0].status, "succeeded");
    assert_eq!(children[1].status, "failed");
    let failure = children[1].failure.clone().expect("failure");
    assert!(!failure.message.contains("secret"));
    let parent = f.log.get(&started.operation_id);
    assert_eq!(parent.failure.expect("failure").category, "partial_failure");
    assert!(!f.service.cancel(&started.operation_id).accepted);
    assert!(!f.service.cancel("missing").accepted);
}

#[tokio::test]
async fn start_validates_before_it_acknowledges() {
    let f = fixture(None, succeed());
    assert!(f.service.start(fetch("../x")).await.is_err());
    let clone = Operation {
        kind: OperationKind::Clone {
            remote_url: "  ".into(),
        },
        ..fetch("new")
    };
    assert_eq!(
        f.service.start(clone).await.expect_err("refused").message,
        "A clone remote is required"
    );
    for count in [0, 101] {
        let repos: Vec<_> = (0..count).map(|i| i.to_string()).collect();
        let repos: Vec<_> = repos.iter().map(String::as_str).collect();
        assert!(
            f.service
                .start_bulk(bulk(&repos, BulkKind::Fetch))
                .await
                .is_err()
        );
    }
    assert!(f.log.all().is_empty());
    let id = f.service.start(fetch(".")).await.expect("started");
    assert!(id.operation_id.starts_with("git_"));
    assert_eq!(f.log.get(&id.operation_id).title, "Fetch");
}

#[tokio::test]
async fn cancelling_a_bulk_operation_waits_for_the_running_child_and_drops_the_queued_one() {
    let release = Arc::new(Semaphore::new(0));
    let f = fixture(None, block(release.clone()));
    let hold = Arc::new(Semaphore::new(0));
    let blocker = {
        let (lanes, dir, hold) = (f.git.lanes.clone(), f.git.root.join("b"), hold.clone());
        let held = Arc::new(Semaphore::new(0));
        let entered = held.clone();
        let task = tokio::spawn(async move {
            lanes
                .in_lane(&GitCtx::default(), &dir, false, async |_| {
                    entered.add_permits(1);
                    hold.acquire().await.expect("open").forget();
                    Ok::<_, GitError>(())
                })
                .await
        });
        held.acquire().await.expect("open").forget();
        task
    };
    let started = f
        .service
        .start_bulk(bulk(&["a", "b"], BulkKind::Pull))
        .await
        .expect("started");
    let [active, queued] = &started.child_operation_ids[..] else {
        panic!("two children");
    };
    until(finished(&f.log, active, "running")).await;
    until(|| f.git.calls.lock().expect("calls").len() == 1).await;
    assert_eq!(f.log.get(queued).status, "queued");
    assert!(f.service.cancel(&started.operation_id).accepted);
    assert!(!f.service.cancel(&started.operation_id).accepted);
    until(finished(&f.log, queued, "cancelled")).await;
    assert_eq!(f.log.get(&started.operation_id).status, "running");
    assert_eq!(f.log.get(active).status, "running");
    assert_eq!(f.log.get(active).cancellable, Some(false));
    release.add_permits(1);
    until(finished(&f.log, &started.operation_id, "cancelled")).await;
    hold.add_permits(1);
    blocker.await.expect("joined").expect("lane");
    assert_eq!(f.git.calls.lock().expect("calls").len(), 1);
    assert!(f.log.all().iter().all(|entry| entry.terminals == 1));
}

#[tokio::test]
async fn the_deadline_cancels_and_reports_a_timeout() {
    let release = Arc::new(Semaphore::new(1));
    let f = fixture(Some(Duration::from_millis(20)), block(release));
    let id = f.service.start(fetch("a")).await.expect("started");
    until(finished(&f.log, &id.operation_id, "failed")).await;
    let failure = f.log.get(&id.operation_id).failure.expect("failure");
    assert_eq!(failure.category, "timeout");
}

#[tokio::test]
async fn shutdown_interrupts_and_waits_and_a_finished_mutation_still_succeeds() {
    let release = Arc::new(Semaphore::new(0));
    let permits = release.clone();
    let f = fixture(
        None,
        Box::new(move |ctx, operation| {
            let release = permits.clone();
            async move {
                release.acquire().await.expect("open").forget();
                if operation.repo == "a" && ctx.cancel.is_cancelled() {
                    return Err(GitError::Cancelled.into());
                }
                Ok(())
            }
            .boxed()
        }),
    );
    let a = f.service.start(fetch("a")).await.expect("a").operation_id;
    let b = f.service.start(fetch("b")).await.expect("b").operation_id;
    until(|| f.git.calls.lock().expect("calls").len() == 2).await;
    let service = f.service.clone();
    let closing = tokio::spawn(async move { service.close().await });
    until(|| f.log.get(&a).cancellable == Some(false)).await;
    assert!(!f.service.cancel(&a).accepted);
    assert!(f.service.start(fetch("c")).await.is_err());
    assert!(!closing.is_finished());
    release.add_permits(2);
    closing.await.expect("closed");
    assert_eq!(f.log.get(&a).status, "interrupted");
    assert_eq!(f.log.get(&b).status, "succeeded");
}

/// Handlers spawn these.
#[tokio::test]
async fn starting_can_be_spawned() {
    fn send<T: Send>(_: &T) {}
    let f = fixture(None, succeed());
    send(&f.service.start(fetch("a")));
    send(&f.service.start_bulk_request(bulk(&["a"], BulkKind::Fetch)));
    send(&f.service.close());
}
