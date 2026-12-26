//! Batches the status reads of repositories whose lanes are already held into
//! one admitted project read. No repository takes another's lane here.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use nerve_git::git::project::{ProjectSnapshot, Repository};
use nerve_git::git::read::{self, run_scheduled};
use nerve_git::git::{ErrorDetail, ErrorKind};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

const MAX_FLIGHTS: usize = 2;
const MAX_BATCH: usize = 128;

const PENDING: u8 = 0;
const STARTED: u8 = 1;
const ABANDONED: u8 = 2;

type Answer = Result<ProjectSnapshot, ErrorDetail>;

struct Request {
    repository: Repository,
    ignored: bool,
    cancel: CancellationToken,
    state: Arc<AtomicU8>,
    answer: oneshot::Sender<Answer>,
}

#[derive(Default)]
struct State {
    pending: VecDeque<Request>,
    flights: usize,
}

#[derive(Default)]
pub(super) struct Batcher {
    state: Mutex<State>,
}

fn cancelled() -> ErrorDetail {
    ErrorDetail::new(ErrorKind::Cancelled, "Git read cancelled", false)
}

/// Moves a request out of `PENDING` for exactly one of its two parties.
fn claim(state: &AtomicU8, next: u8) -> bool {
    state
        .compare_exchange(PENDING, next, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

impl Batcher {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A cancel returns at once while the read has not started; a started read is
    /// awaited, so that the caller's lane covers it.
    pub(super) async fn enqueue(
        self: &Arc<Self>,
        repository: Repository,
        ignored: bool,
        cancel: &CancellationToken,
    ) -> Answer {
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let (answer, mut receiver) = oneshot::channel();
        let state = Arc::new(AtomicU8::new(PENDING));
        {
            let mut queue = self.lock();
            queue.pending.push_back(Request {
                repository,
                ignored,
                cancel: cancel.clone(),
                state: Arc::clone(&state),
                answer,
            });
            if queue.flights < MAX_FLIGHTS {
                queue.flights += 1;
                tokio::spawn(Arc::clone(self).fly());
            }
        }
        let early = tokio::select! {
            biased;
            () = cancel.cancelled() => None,
            answer = &mut receiver => Some(answer),
        };
        let answer = match early {
            Some(answer) => answer,
            None if claim(&state, ABANDONED) => return Err(cancelled()),
            None => receiver.await,
        };
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        answer.map_err(|_| ErrorDetail::new(ErrorKind::Internal, "Git read was lost", false))?
    }

    async fn fly(self: Arc<Self>) {
        loop {
            // Lets the other callers of this turn join the batch.
            tokio::task::yield_now().await;
            let batch = {
                let mut queue = self.lock();
                queue
                    .pending
                    .retain(|request| request.state.load(Ordering::Acquire) != ABANDONED);
                let Some(ignored) = queue.pending.front().map(|request| request.ignored) else {
                    queue.flights -= 1;
                    return;
                };
                let mut batch = Vec::new();
                let mut rest = VecDeque::new();
                for request in queue.pending.drain(..) {
                    if request.ignored == ignored && batch.len() < MAX_BATCH {
                        batch.push(request);
                    } else {
                        rest.push_back(request);
                    }
                }
                queue.pending = rest;
                batch
            };
            execute(batch).await;
        }
    }
}

async fn execute(batch: Vec<Request>) {
    let ignored = batch.first().is_some_and(|request| request.ignored);
    let stop = CancellationToken::new();
    // The batch is stopped once every one of its callers gave up.
    let tokens: Vec<CancellationToken> =
        batch.iter().map(|request| request.cancel.clone()).collect();
    let stopped = stop.clone();
    let abandoned = async move {
        for token in tokens {
            token.cancelled_owned().await;
        }
        stopped.cancel();
        std::future::pending::<()>().await;
    };
    let mut selected: Option<Vec<usize>> = None;
    let read = run_scheduled(&stop, None, |admitted| {
        let selected = selected.get_or_insert_with(|| {
            (0..batch.len())
                .filter(|&index| {
                    let request = &batch[index];
                    !request.cancel.is_cancelled() && claim(&request.state, STARTED)
                })
                .collect()
        });
        let repositories: Vec<Repository> = selected
            .iter()
            .map(|&index| batch[index].repository.clone())
            .collect();
        async move {
            if repositories.is_empty() {
                return Err(cancelled());
            }
            read::project_snapshots(repositories, ignored, &admitted).await
        }
    });
    let result = tokio::select! {
        result = read => result,
        () = abandoned => return,
    };
    let selected = selected.unwrap_or_default();
    let mut answers: Vec<Option<Answer>> = batch.iter().map(|_| None).collect();
    match result {
        Ok(results) if results.len() == selected.len() => {
            for (index, result) in selected.into_iter().zip(results) {
                let expected = &batch[index].repository;
                let same = [
                    (&expected.work_dir, &result.repository.work_dir),
                    (&expected.git_dir, &result.repository.git_dir),
                    (&expected.common_dir, &result.repository.common_dir),
                ]
                .iter()
                .all(|(a, b)| super::same_path(a.as_ref(), b.as_ref()))
                    && expected.relative_path == result.repository.relative_path;
                answers[index] = Some(if same {
                    result.snapshot
                } else {
                    Err(ErrorDetail::new(
                        ErrorKind::Internal,
                        "Invalid native Git batch repository identity",
                        false,
                    ))
                });
            }
        }
        Ok(_) => {}
        Err(error) => answers.fill_with(|| Some(Err(error.clone()))),
    }
    for (request, answer) in batch.into_iter().zip(answers) {
        if let Some(answer) = answer {
            let _ = request.answer.send(answer);
        }
    }
}
