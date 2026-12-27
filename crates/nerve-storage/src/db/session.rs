//! What a job works with: the connection, transactions and commit hooks.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use rusqlite::Connection;

type Hook = Box<dyn FnOnce() + Send>;

/// The database as one job sees it.
pub struct Session<'db> {
    connection: &'db mut Connection,
    in_transaction: bool,
    hooks: Vec<Hook>,
    hook_panicked: bool,
}

impl<'db> Session<'db> {
    pub(super) fn new(connection: &'db mut Connection) -> Self {
        Session {
            connection,
            in_transaction: false,
            hooks: Vec::new(),
            hook_panicked: false,
        }
    }

    /// Repository functions take this, so they compose inside one job.
    pub fn conn(&self) -> &Connection {
        self.connection
    }

    /// Runs `work` in a `BEGIN IMMEDIATE` transaction, or joins the one already open: there are
    /// no savepoints. An error or a panic rolls back, and the original failure wins.
    pub fn transaction<T, E: From<rusqlite::Error>>(
        &mut self,
        work: impl FnOnce(&mut Session<'db>) -> Result<T, E>,
    ) -> Result<T, E> {
        if self.in_transaction {
            return work(self);
        }
        self.connection.execute_batch("BEGIN IMMEDIATE")?;
        self.in_transaction = true;
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let value = work(self)?;
            self.connection.execute_batch("COMMIT")?;
            Ok::<T, E>(value)
        }));
        self.in_transaction = false;
        match outcome {
            Ok(Ok(value)) => {
                self.run_hooks();
                Ok(value)
            }
            Ok(Err(error)) => {
                self.roll_back();
                Err(error)
            }
            Err(panic) => {
                self.roll_back();
                resume_unwind(panic)
            }
        }
    }

    /// Runs `hook` as soon as the outermost transaction commits, or at once outside one. A
    /// rollback drops it. Hooks only change memory: they never wait and never call the `Db`.
    pub fn after_commit(&mut self, hook: impl FnOnce() + Send + 'static) {
        self.hooks.push(Box::new(hook));
        if !self.in_transaction {
            self.run_hooks();
        }
    }

    fn run_hooks(&mut self) {
        for hook in std::mem::take(&mut self.hooks) {
            if let Err(panic) = catch_unwind(AssertUnwindSafe(hook)) {
                self.hook_panicked = true;
                resume_unwind(panic);
            }
        }
    }

    pub(super) fn hook_panicked(&self) -> bool {
        self.hook_panicked
    }

    /// Ends whatever a job left open, also a transaction it began by hand.
    pub(super) fn roll_back(&mut self) {
        self.hooks.clear();
        if !self.connection.is_autocommit()
            && let Err(error) = self.connection.execute_batch("ROLLBACK")
        {
            tracing::error!(%error, "could not roll back a database transaction");
        }
    }
}
