use std::sync::atomic::AtomicUsize;

use tokio::sync::Semaphore;

use super::*;

#[derive(Debug)]
struct Overview {
    repo: PathBuf,
    stale: bool,
}

struct Reads {
    coalescer: Coalescer<Overview>,
    gate: Arc<Semaphore>,
    started: AtomicUsize,
}

impl Reads {
    fn new() -> Self {
        Self {
            coalescer: Coalescer::new(|overview| overview.stale = true),
            gate: Arc::new(Semaphore::new(0)),
            started: AtomicUsize::new(0),
        }
    }

    async fn read(&self, repo: &str) -> Result<Arc<Overview>, Error> {
        let path = PathBuf::from(repo);
        self.coalescer
            .read("p", path.clone(), |cancel| {
                self.started.fetch_add(1, Ordering::SeqCst);
                let (gate, repo) = (self.gate.clone(), path.clone());
                async move {
                    tokio::select! {
                        () = cancel.cancelled() => Err(GitError::Cancelled.into()),
                        permit = gate.acquire() => {
                            drop(permit);
                            Ok(Overview { repo, stale: false })
                        }
                    }
                }
                .boxed()
            })
            .await
    }

    /// Lets every read finish.
    fn release(&self) {
        self.gate.add_permits(Semaphore::MAX_PERMITS >> 1);
    }
}

#[tokio::test]
async fn concurrent_reads_of_one_repository_share_one() {
    let reads = Reads::new();
    let (a, b, c, ()) = tokio::join!(
        reads.read("/a"),
        reads.read("/a"),
        reads.read("/b"),
        async { reads.release() },
    );
    assert!(Arc::ptr_eq(&a.unwrap(), &b.unwrap()));
    assert_eq!(c.unwrap().repo, Path::new("/b"));
    assert_eq!(reads.started.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn an_uncertain_invalidation_only_marks_the_running_read_stale() {
    let reads = Reads::new();
    let (read, ()) = tokio::join!(reads.read("/a"), async {
        reads.coalescer.invalidate("p", true, None);
        reads.release();
    });
    assert!(read.unwrap().stale);
}

#[tokio::test]
async fn a_repository_invalidation_leaves_the_other_reads() {
    let reads = Reads::new();
    let (a, b, ()) = tokio::join!(reads.read("/a"), reads.read("/b"), async {
        reads
            .coalescer
            .invalidate("p", false, Some(Path::new("/a")));
        tokio::task::yield_now().await;
        reads.release();
    });
    assert!(a.is_err());
    assert!(!b.unwrap().stale);
}

#[tokio::test]
async fn a_closed_coalescer_refuses_reads() {
    let reads = Reads::new();
    reads.coalescer.close().await;
    let error = reads.read("/a").await.unwrap_err();
    assert!(error.into_service().message.contains("closed"));
}
