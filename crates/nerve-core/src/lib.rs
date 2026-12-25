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
mod background;
pub mod change;
pub mod clock;
pub mod compaction;
pub mod context;
mod conversations;
mod delegation;
pub mod engine;
pub mod error;
pub mod event;
pub mod inputs;
mod live;
pub mod ports;
mod recovery;
mod runner;
mod scheduler;
mod status;
pub mod store;
mod tool_calls;
mod turn;
mod unit;
mod warming;

pub use change::{Change, ChangeSink, ToolCallChange};
pub use clock::{Clock, IdSource, RandomIds, SystemClock};
pub use conversations::{Configure, NewProject, PreviewTarget, validate_title};
pub use engine::{Engine, Options, Ports};
pub use error::{Error, ErrorKind, Result};
pub use event::Event;
pub use inputs::{Notice, Submitted};
pub use store::events::HistoryPage;

#[cfg(test)]
#[path = "tests/lib.rs"]
pub(crate) mod tests;
