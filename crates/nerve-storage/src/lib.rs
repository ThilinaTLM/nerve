//! The Nerve home: layout, locks, atomic files, secrets and the database.
//!
//! The layout and every file format are frozen: the last TypeScript release must be able to
//! open a home this server used.
//!
//! Locks a database job may take, and therefore never held while waiting for [`db::Db`]:
//! none. The per-path queues of [`files`] are not taken inside jobs: a job does no file I/O.

pub mod db;
mod error;
pub mod files;
pub mod home;
pub mod lease;
pub mod lock;
pub mod migrator;
pub mod paths;
pub mod process;
mod random;
pub mod secrets;
mod time;
pub mod token;
pub mod tools;

pub use error::StorageError;
