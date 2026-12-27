use std::sync::atomic::{AtomicUsize, Ordering};

use nerve_git::cli::GitCommandError;
use tokio::sync::Semaphore;
use tokio::time::sleep;

use super::*;

type Cache = RemoteCache<u32>;

fn key(name: &str) -> (String, String) {
    ("p".into(), name.into())
}

fn cache() -> (Arc<Cache>, Arc<AtomicUsize>) {
    let settled = Arc::new(AtomicUsize::new(0));
    let count = settled.clone();
    let cache = Cache::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    });
    (Arc::new(cache), settled)
}

fn gh_failure(stderr: &str, code: Option<i32>) -> Error {
    let command = GitCommandError::new("gh issue list", code, stderr.into(), String::new());
    GitError::from(command).into()
}

async fn settle() {
    sleep(Duration::from_millis(1)).await;
}

#[tokio::test(start_paused = true)]
async fn reads_never_wait_coalesce_refreshes_and_keep_stale_values() {
    let (cache, settled) = cache();
    let gate = Arc::new(Semaphore::new(0));
    let load = |value: Result<u32, Error>| {
        let gate = gate.clone();
        move |_| async move {
            gate.acquire().await.expect("open").forget();
            value
        }
    };
    let never = |_| async { panic!("coalesced") };
    let first = cache.read(key("a"), load(Ok(1)), false).expect("read");
    assert_eq!(first.status, GithubCacheStatus::Loading);
    assert!(cache.read(key("a"), never, true).expect("read").refreshing);
    gate.add_permits(1);
    settle().await;
    let fresh = cache.read(key("a"), never, false).expect("read");
    assert_eq!(fresh.status, GithubCacheStatus::Fresh);
    assert_eq!(fresh.value, Some(1));
    assert_eq!(settled.load(Ordering::SeqCst), 1);

    let failing = load(Err(gh_failure("HTTP 404: secret/path", Some(1))));
    let stale = cache.read(key("a"), failing, true).expect("read");
    assert_eq!(stale.status, GithubCacheStatus::Stale);
    gate.add_permits(1);
    settle().await;
    let failed = cache.read(key("a"), never, false).expect("read");
    assert_eq!(failed.status, GithubCacheStatus::Stale);
    assert_eq!(failed.value, Some(1));
    assert_eq!(failed.updated_at, fresh.updated_at);
    assert_eq!(failed.failure_code.as_deref(), Some("GH_NOT_FOUND"));

    sleep(TTL).await;
    cache.read(key("a"), load(Ok(2)), false).expect("due again");
    gate.add_permits(1);
    settle().await;
    let again = cache.read(key("a"), never, false).expect("read");
    assert_eq!((again.value, again.failure_code), (Some(2), None));
}

#[tokio::test(start_paused = true)]
async fn a_cold_failure_is_unavailable_and_eviction_cancels() {
    let (cache, settled) = cache();
    let fails = |_| async { Err(gh_failure("nothing known", Some(1))) };
    cache.read(key("cold"), fails, false).expect("read");
    settle().await;
    let cold = cache.read(key("cold"), fails, false).expect("read");
    assert_eq!(cold.status, GithubCacheStatus::Unavailable);
    assert_eq!(cold.failure_code, None);
    assert_eq!(settled.load(Ordering::SeqCst), 1);
    let cancelled = Arc::new(AtomicUsize::new(0));
    let waits = |count: Arc<AtomicUsize>| {
        move |cancel: CancellationToken| async move {
            cancel.cancelled().await;
            count.fetch_add(1, Ordering::SeqCst);
            Ok(9)
        }
    };
    for index in 0..=LIMIT {
        let name = format!("k{index}");
        cache
            .read(key(&name), waits(cancelled.clone()), false)
            .expect("read");
    }
    settle().await;
    assert_eq!(
        cancelled.load(Ordering::SeqCst),
        1,
        "the oldest waiting load"
    );
    cache.close().await;
    assert_eq!(cancelled.load(Ordering::SeqCst), LIMIT + 1);
    assert_eq!(
        settled.load(Ordering::SeqCst),
        1,
        "no news after eviction or close"
    );
    assert!(cache.read(key("x"), fails, false).is_err());
}

#[test]
fn gh_diagnostics_become_fixed_codes() {
    for (stderr, exit, expected) in [
        ("spawn gh ENOENT", None, "GH_CLI_UNAVAILABLE"),
        ("please run: gh auth login", Some(4), "GH_AUTH_REQUIRED"),
        (
            "API rate limit already exceeded",
            Some(1),
            "GH_RATE_LIMITED",
        ),
        ("no git remotes found", Some(1), "GH_NO_REMOTE"),
        (
            "none of the git remotes configured point to a known GitHub host",
            Some(1),
            "GH_NO_GITHUB_REMOTE",
        ),
        ("HTTP 403: token ghp_x", Some(1), "GH_FORBIDDEN"),
        ("dial tcp: lookup failed", Some(1), "GH_API_UNAVAILABLE"),
        ("HTTP 502 Bad Gateway", Some(1), "GH_API_UNAVAILABLE"),
    ] {
        assert_eq!(
            failure_code(&gh_failure(stderr, exit)).as_deref(),
            Some(expected),
            "{stderr}"
        );
    }
    assert_eq!(
        failure_code(&Error::workflow(409, "GH_PR_UPDATED", "x")),
        None
    );
}
