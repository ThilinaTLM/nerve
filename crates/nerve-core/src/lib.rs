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

pub mod assets;
pub mod change;
pub mod clock;
pub mod compaction;
pub mod context;
pub mod engine;
pub mod error;
pub mod event;
pub mod inputs;
mod live;
mod runner;
mod scheduler;
mod status;
mod turn;
mod pending;
mod conversations;
mod recovery;
mod tool_calls;
pub mod ports;
mod unit;
pub mod store;

pub use change::{Change, ChangeSink, ToolCallChange};
pub use engine::{Engine, Options, Ports};
pub use inputs::{Notice, Submitted};
pub use conversations::NewProject;
pub use clock::{Clock, IdSource, RandomIds, SystemClock};
pub use error::{Error, ErrorKind, Result};
pub use event::Event;

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
