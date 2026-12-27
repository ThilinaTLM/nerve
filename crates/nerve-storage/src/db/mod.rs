//! The core database: one thread owns the only writing connection, and work is submitted to
//! it as jobs in call order.
//!
//! A job runs to its end without interruption, so a check followed by a write in one job is
//! safe. Jobs are short: SQL and memory only.

mod migrations;
mod session;
mod worker;

#[cfg(feature = "test-gate")]
mod gate;

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

pub use rusqlite;
pub use session::Session;

#[cfg(feature = "test-gate")]
pub use gate::{JobGate, JobId, JobKind, PendingJob};
pub use migrations::{MIGRATIONS, Migration, checksum};

use worker::{Job, Submitter};

/// Called once, with the panic message, when the database can no longer be trusted to match
/// memory. The server ends the process through its fatal path; recovery runs at the next start.
pub type FatalHandler = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("{0}")]
    Schema(String),
    #[error("The database job panicked: {0}")]
    Panicked(String),
    /// A critical job or a commit hook panicked earlier.
    #[error("The database stopped after a failure; restart Nerve.")]
    Failed,
    #[error("The database is closed.")]
    Closed,
    #[error("A database job cannot wait for another database job.")]
    Reentrant,
}

/// The handle to the database. Cloning shares the thread and the connection.
#[derive(Clone)]
pub struct Db {
    submitter: Arc<Submitter>,
}

impl Db {
    /// Opens the database, creating and migrating it as needed.
    pub fn open(path: impl AsRef<Path>, fatal: FatalHandler) -> Result<Db, DbError> {
        let connection = open_connection(path.as_ref())?;
        Ok(Db {
            submitter: Arc::new(Submitter::thread(connection, fatal)?),
        })
    }

    /// Like [`Db::open`], but no thread is started: jobs wait until the gate releases them.
    #[cfg(feature = "test-gate")]
    pub fn open_gated(
        path: impl AsRef<Path>,
        fatal: FatalHandler,
    ) -> Result<(Db, JobGate), DbError> {
        let connection = open_connection(path.as_ref())?;
        let (submitter, gate) = gate::open(connection, fatal);
        Ok((
            Db {
                submitter: Arc::new(submitter),
            },
            gate,
        ))
    }

    /// Queues `job` now, in call order. The returned future only waits for the result, and
    /// dropping it does not cancel the job. A panic rolls back and fails this caller alone.
    pub fn call<T, E>(
        &self,
        job: impl FnOnce(&mut Session) -> Result<T, E> + Send + 'static,
    ) -> impl Future<Output = Result<T, E>> + Send + 'static
    where
        T: Send + 'static,
        E: From<DbError> + Send + 'static,
    {
        self.submit(false, job)
    }

    /// Like [`Db::call`], for jobs that keep memory and database in step (every job of the
    /// conversation engine). A panic rolls back, calls the fatal handler and stops the database.
    pub fn call_critical<T, E>(
        &self,
        job: impl FnOnce(&mut Session) -> Result<T, E> + Send + 'static,
    ) -> impl Future<Output = Result<T, E>> + Send + 'static
    where
        T: Send + 'static,
        E: From<DbError> + Send + 'static,
    {
        self.submit(true, job)
    }

    /// [`Db::call`] for synchronous callers outside the async runtime.
    pub fn blocking_call<T, E>(
        &self,
        job: impl FnOnce(&mut Session) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<DbError> + Send + 'static,
    {
        let (job, result) = package(false, job);
        self.submitter.submit_now(job)?;
        let mut result = result;
        // A gated job has already run, and then this may be called inside a runtime.
        if let Ok(result) = result.try_recv() {
            return result;
        }
        result
            .blocking_recv()
            .unwrap_or_else(|_| Err(self.submitter.stopped().into()))
    }

    /// Runs the queued jobs, closes the connection and joins the thread. Later calls fail.
    pub fn close(&self) {
        self.submitter.close();
    }

    fn submit<T, E>(
        &self,
        critical: bool,
        job: impl FnOnce(&mut Session) -> Result<T, E> + Send + 'static,
    ) -> impl Future<Output = Result<T, E>> + Send + 'static
    where
        T: Send + 'static,
        E: From<DbError> + Send + 'static,
    {
        let (job, result) = package(critical, job);
        let refused = self.submitter.submit(job).err();
        let submitter = Arc::clone(&self.submitter);
        async move {
            if let Some(error) = refused {
                return Err(error.into());
            }
            result
                .await
                .unwrap_or_else(|_| Err(submitter.stopped().into()))
        }
    }
}

type Reply<T, E> = tokio::sync::oneshot::Receiver<Result<T, E>>;

/// Wraps a typed job and its reply into the form the queue holds.
fn package<T, E>(
    critical: bool,
    job: impl FnOnce(&mut Session) -> Result<T, E> + Send + 'static,
) -> (Job, Reply<T, E>)
where
    T: Send + 'static,
    E: From<DbError> + Send + 'static,
{
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let run = Box::new(move |session: &mut Session<'_>| {
        let outcome = catch_unwind(AssertUnwindSafe(|| job(session)));
        let (panic, result) = match outcome {
            Ok(result) => (None, result),
            Err(panic) => {
                let message = worker::panic_message(panic.as_ref());
                (
                    Some(message.clone()),
                    Err(DbError::Panicked(message).into()),
                )
            }
        };
        let reply = Box::new(move || {
            // The caller may have stopped waiting.
            let _ = sender.send(result);
        });
        worker::Completed { panic, reply }
    });
    (Job { critical, run }, receiver)
}

/// A read-only connection for tools that must not change a home.
pub fn open_read_only(path: impl AsRef<Path>) -> Result<rusqlite::Connection, DbError> {
    let connection = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    disable_double_quoted_strings(&connection)?;
    Ok(connection)
}

/// The settings every released server used. `synchronous` is the default of Node's build.
fn open_connection(path: &Path) -> Result<rusqlite::Connection, DbError> {
    let mut connection = rusqlite::Connection::open(path)?;
    disable_double_quoted_strings(&connection)?;
    connection.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA synchronous=FULL;",
    )?;
    migrations::migrate(&mut connection)?;
    Ok(connection)
}

/// Node builds SQLite this way: a misspelled column name is an error, not a string.
fn disable_double_quoted_strings(connection: &rusqlite::Connection) -> rusqlite::Result<()> {
    use rusqlite::config::DbConfig;
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DML, false)?;
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DDL, false)?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
