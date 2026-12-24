//! The Nerve home: layout, locks, atomic files, secrets and the database.
//!
//! The layout and every file format are frozen: the last TypeScript release must be able to
//! open a home this server used.
//!
//! Locks a database job may take, and therefore never held while waiting for [`db::Db`]:
//! none.

pub mod db;
