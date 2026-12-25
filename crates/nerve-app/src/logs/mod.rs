//! The application logs tab: the server's stored logs, filtered, paged back
//! and pruned (the web's `LogsPane`).

pub mod entry;
mod model;
mod pane;

pub use pane::LogsPane;
