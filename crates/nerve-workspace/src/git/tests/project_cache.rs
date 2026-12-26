use std::sync::atomic::AtomicUsize;

use tokio::sync::Semaphore;

use super::*;

#[derive(Debug)]
struct Data {
    version: usize,
    stale: Stale,
}

impl Data {
    fn stale(&self) -> bool {
        self.stale.load(Ordering::Acquire)
    }
}

/// Loads that finish when permitted, and ignore their token.
#[derive(Clone)]
struct Loads {
    gate: Arc<Semaphore>,
    started: Arc<AtomicUsize>,
    tokens: Arc<Mutex<Vec<CancellationToken>>>,
}

impl Loads {
    fn new() -> Self {
        Self {
            gate: Arc::new(Semaphore::new(0)),
            started: Arc::default(),
            tokens: Arc::default(),
        }
    }

    fn loader(&self) -> Loader<Data> {
        let loads = self.clone();
        Arc::new(move |cancel, stale| {
            let version = loads.started.fetch_add(1, Ordering::SeqCst);
            lock(&loads.tokens).push(cancel);
            let gate = loads.gate.clone();
            async move {
                gate.acquire().await.expect("gate").forget();
                Ok(Data { version, stale })
            }
            .boxed()
        })
    }

    fn started(&self) -> usize {
        self.started.load(Ordering::SeqCst)
    }

    async fn settle(&self) {
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
    }
}

type Cache = Arc<ProjectCache<Data>>;

fn get(cache: &Cache, root: &'static str, loads: &Loads, supersede: bool) -> Reading {
    let (cache, load) = (cache.clone(), loads.loader());
    tokio::spawn(async move { cache.get("p", root, load, supersede).await })
}

type Reading = tokio::task::JoinHandle<Result<Arc<Data>, Error>>;

#[tokio::test(start_paused = true)]
async fn uncertain_polls_do_not_cancel_and_earn_one_follow_up() {
    let (cache, loads) = (Cache::default(), Loads::new());
    let first = get(&cache, "/root", &loads, false);
    loads.settle().await;
    for _ in 0..3 {
        tokio::time::advance(Duration::from_secs(10)).await;
        cache.invalidate("p", true);
    }
    let joined = get(&cache, "/root", &loads, false);
    loads.settle().await;
    assert_eq!(loads.started(), 1);
    loads.gate.add_permits(1);
    let data = first.await.unwrap().unwrap();
    assert!(data.stale(), "never relabelled fresh");
    assert!(Arc::ptr_eq(&data, &joined.await.unwrap().unwrap()));
    loads.settle().await;
    assert_eq!(loads.started(), 2);

    cache.invalidate("p", true);
    loads.gate.add_permits(1);
    loads.settle().await;
    for _ in 0..3 {
        cache.invalidate("p", true);
        loads.settle().await;
    }
    assert_eq!(loads.started(), 2, "no idle retry loop");
    cache.invalidate("p", false);
    assert!(
        lock(&loads.tokens)
            .iter()
            .all(CancellationToken::is_cancelled)
    );
    cache.close().await;
}

#[tokio::test(start_paused = true)]
async fn hard_invalidation_and_supersession_reject_older_consumers() {
    let (cache, loads) = (Cache::default(), Loads::new());
    let listing = get(&cache, "/root", &loads, false);
    loads.settle().await;
    cache.invalidate("p", false);
    assert!(listing.await.unwrap().is_err());

    let stalled = get(&cache, "/root", &loads, false);
    loads.settle().await;
    let forced = get(&cache, "/root", &loads, true);
    loads.settle().await;
    assert!(stalled.await.unwrap().is_err());
    loads.gate.add_permits(3);
    forced.await.unwrap().unwrap();
    cache.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_time_to_live_starts_at_completion() {
    let (cache, loads) = (Cache::default(), Loads::new());
    let pending = get(&cache, "/a", &loads, false);
    loads.settle().await;
    tokio::time::advance(TTL * 3).await;
    let joined = get(&cache, "/a", &loads, false);
    loads.settle().await;
    assert_eq!(loads.started(), 1);
    loads.gate.add_permits(1);
    assert_eq!(pending.await.unwrap().unwrap().version, 0);
    joined.await.unwrap().unwrap();

    let held = get(&cache, "/a", &loads, false).await.unwrap().unwrap();
    assert_eq!(held.version, 0);
    tokio::time::advance(TTL + Duration::from_millis(1)).await;
    loads.gate.add_permits(2);
    let expired = get(&cache, "/a", &loads, false).await.unwrap().unwrap();
    assert_eq!(expired.version, 1);
    let moved = get(&cache, "/b", &loads, false).await.unwrap().unwrap();
    assert_eq!(moved.version, 2);
}

#[tokio::test]
async fn closing_rejects_consumers_and_waits_for_the_work() {
    let (cache, loads) = (Cache::default(), Loads::new());
    let pending = get(&cache, "/root", &loads, false);
    loads.settle().await;
    let closing = tokio::spawn({
        let cache = cache.clone();
        async move { cache.close().await }
    });
    assert!(pending.await.unwrap().is_err());
    loads.settle().await;
    assert!(!closing.is_finished());
    loads.gate.add_permits(1);
    closing.await.unwrap();
    assert!(get(&cache, "/root", &loads, false).await.unwrap().is_err());
}
