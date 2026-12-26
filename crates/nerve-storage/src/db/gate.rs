//! The test gate: jobs wait until a test releases them, in any order, on the test's thread.
//! No database thread runs, so a current-thread runtime with paused time stays deterministic.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::Connection;

use super::worker::{self, Job, Submitter};
use super::{DbError, FatalHandler};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JobId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Call,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingJob {
    pub id: JobId,
    pub kind: JobKind,
}

#[derive(Default)]
struct Queue {
    next: u64,
    jobs: Vec<(JobId, Job)>,
    closed: bool,
}

pub(super) struct Gated {
    queue: Mutex<Queue>,
    connection: Mutex<Option<Connection>>,
    failed: AtomicBool,
    fatal: FatalHandler,
}

/// The test's side of a gated database. Dropping it and the `Db` discards the parked jobs,
/// which models a kill: reopen the same file afterwards.
pub struct JobGate {
    gated: Arc<Gated>,
}

pub(super) fn open(connection: Connection, fatal: FatalHandler) -> (Submitter, JobGate) {
    let gated = Arc::new(Gated {
        queue: Mutex::default(),
        connection: Mutex::new(Some(connection)),
        failed: AtomicBool::new(false),
        fatal,
    });
    (Submitter::Gated(Arc::clone(&gated)), JobGate { gated })
}

impl JobGate {
    /// The parked jobs in submission order.
    pub fn pending(&self) -> Vec<PendingJob> {
        let queue = lock(&self.gated.queue);
        queue
            .jobs
            .iter()
            .map(|(id, job)| PendingJob {
                id: *id,
                kind: if job.critical {
                    JobKind::Critical
                } else {
                    JobKind::Call
                },
            })
            .collect()
    }

    /// Runs a parked job with its hooks and panic rules, then completes its future. Returns
    /// whether the job was parked.
    pub fn release(&self, id: JobId) -> bool {
        let job = {
            let mut queue = lock(&self.gated.queue);
            let position = queue.jobs.iter().position(|(job, _)| *job == id);
            position.map(|position| queue.jobs.remove(position).1)
        };
        let Some(job) = job else {
            return false;
        };
        self.gated.run(job);
        true
    }
}

impl Drop for JobGate {
    fn drop(&mut self) {
        self.gated.close();
    }
}

impl Gated {
    pub fn park(&self, job: Job) -> Result<(), DbError> {
        if self.failed() {
            return Err(DbError::Failed);
        }
        let mut queue = lock(&self.queue);
        if queue.closed {
            return Err(DbError::Closed);
        }
        queue.next += 1;
        let id = JobId(queue.next);
        queue.jobs.push((id, job));
        Ok(())
    }

    pub fn run_now(&self, job: Job) -> Result<(), DbError> {
        if self.failed() {
            return Err(DbError::Failed);
        }
        if lock(&self.queue).closed {
            return Err(DbError::Closed);
        }
        self.run(job);
        Ok(())
    }

    fn run(&self, job: Job) {
        // Dropping a job fails its caller.
        if self.failed() {
            return;
        }
        if let Some(connection) = lock(&self.connection).as_mut() {
            worker::run(connection, job, &self.failed, &self.fatal);
        }
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// Discards the parked jobs: unlike [`super::Db::close`] with a thread, none runs.
    pub fn close(&self) {
        let jobs = {
            let mut queue = lock(&self.queue);
            queue.closed = true;
            std::mem::take(&mut queue.jobs)
        };
        drop(jobs);
        lock(&self.connection).take();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
