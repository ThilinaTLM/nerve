//! The job queue and the thread that runs it.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use rusqlite::Connection;

use super::{DbError, FatalHandler, Session};

thread_local! {
    static IN_JOB: Cell<bool> = const { Cell::new(false) };
}

/// What a job left: the panic message, if it panicked, and how to answer its caller.
pub(super) struct Completed {
    pub panic: Option<String>,
    pub reply: Box<dyn FnOnce()>,
}

pub(super) struct Job {
    pub critical: bool,
    pub run: Box<dyn FnOnce(&mut Session<'_>) -> Completed + Send>,
}

pub(super) enum Message {
    Job(Job),
    Close,
}

/// Where submitted jobs go.
pub(super) enum Submitter {
    Thread {
        queue: mpsc::Sender<Message>,
        failed: Arc<AtomicBool>,
        thread: Mutex<Option<JoinHandle<()>>>,
        closed: AtomicBool,
    },
    #[cfg(feature = "test-gate")]
    Gated(Arc<super::gate::Gated>),
}

impl Submitter {
    pub fn thread(mut connection: Connection, fatal: FatalHandler) -> Result<Self, DbError> {
        let (queue, jobs) = mpsc::channel::<Message>();
        let failed = Arc::new(AtomicBool::new(false));
        let thread_failed = Arc::clone(&failed);
        let thread = std::thread::Builder::new()
            .name("nerve-db".into())
            .spawn(move || {
                while let Ok(Message::Job(job)) = jobs.recv() {
                    // Dropping a job fails its caller.
                    if thread_failed.load(Ordering::Acquire) {
                        continue;
                    }
                    run(&mut connection, job, &thread_failed, &fatal);
                }
                if let Err((_, error)) = connection.close() {
                    tracing::error!(%error, "could not close the database");
                }
            })
            .map_err(|error| {
                DbError::Schema(format!("Could not start the database thread: {error}"))
            })?;
        Ok(Submitter::Thread {
            queue,
            failed,
            thread: Mutex::new(Some(thread)),
            closed: AtomicBool::new(false),
        })
    }

    pub fn submit(&self, job: Job) -> Result<(), DbError> {
        if IN_JOB.get() {
            debug_assert!(false, "a database job submitted another database job");
            return Err(DbError::Reentrant);
        }
        match self {
            Submitter::Thread {
                queue,
                failed,
                closed,
                ..
            } => {
                if failed.load(Ordering::Acquire) {
                    return Err(DbError::Failed);
                }
                if closed.load(Ordering::Acquire) {
                    return Err(DbError::Closed);
                }
                queue.send(Message::Job(job)).map_err(|_| DbError::Closed)
            }
            #[cfg(feature = "test-gate")]
            Submitter::Gated(gate) => gate.park(job),
        }
    }

    /// For a caller that blocks: a gated database runs the job at once.
    pub fn submit_now(&self, job: Job) -> Result<(), DbError> {
        #[cfg(feature = "test-gate")]
        if let Submitter::Gated(gate) = self {
            return gate.run_now(job);
        }
        self.submit(job)
    }

    /// Why a job that was accepted never answered.
    pub fn stopped(&self) -> DbError {
        let failed = match self {
            Submitter::Thread { failed, .. } => failed.load(Ordering::Acquire),
            #[cfg(feature = "test-gate")]
            Submitter::Gated(gate) => gate.failed(),
        };
        if failed {
            DbError::Failed
        } else {
            DbError::Closed
        }
    }

    pub fn close(&self) {
        match self {
            Submitter::Thread {
                queue,
                thread,
                closed,
                ..
            } => {
                closed.store(true, Ordering::Release);
                // The thread is gone already when this fails.
                let _ = queue.send(Message::Close);
                let thread = thread.lock().unwrap_or_else(PoisonError::into_inner).take();
                // A job that held the last handle drops it on the database thread, which
                // cannot join itself. It stops at the message above.
                if let Some(thread) = thread
                    && thread.thread().id() != std::thread::current().id()
                    && thread.join().is_err()
                {
                    tracing::error!("the database thread panicked");
                }
            }
            #[cfg(feature = "test-gate")]
            Submitter::Gated(gate) => gate.close(),
        }
    }
}

impl Drop for Submitter {
    fn drop(&mut self) {
        self.close();
    }
}

/// Runs one job and applies the panic rules.
pub(super) fn run(
    connection: &mut Connection,
    job: Job,
    failed: &AtomicBool,
    fatal: &FatalHandler,
) {
    let mut session = Session::new(connection);
    IN_JOB.set(true);
    let completed = (job.run)(&mut session);
    IN_JOB.set(false);
    // Also a job that ended with a transaction of its own still open.
    session.roll_back();
    if session.hook_panicked() || (job.critical && completed.panic.is_some()) {
        failed.store(true, Ordering::Release);
        fatal(
            completed
                .panic
                .as_deref()
                .unwrap_or("a commit hook panicked"),
        );
    }
    (completed.reply)();
}

pub(super) fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(ToString::to_string)
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}
