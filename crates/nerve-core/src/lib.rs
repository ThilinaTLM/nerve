//! Conversations and the agent runtime: history, the run loop, model context, compaction,
//! tool calls, sub-agents, background commands and titles.
//!
//! Plan: `docs/proposals/rust-migration/areas/05-conversation-engine.md`.
//!
//! Every step that was synchronous JavaScript is one database job ([`unit`]): the job reads
//! and writes SQLite, stages its memory changes and records its client changes, and both are
//! applied when it commits, before the next job starts.
//!
//! Locks a database job may take, and therefore never held while waiting for
//! [`nerve_storage::db::Db`]: none yet.

pub mod change;
pub mod clock;
pub mod error;
pub mod event;
pub mod ports;

pub use change::{Change, ChangeSink, ToolCallChange};
pub use clock::{Clock, IdSource, RandomIds, SystemClock};
pub use error::{Error, ErrorKind, Result};
pub use event::Event;
