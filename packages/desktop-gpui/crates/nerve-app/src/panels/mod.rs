//! The panels the docks can hold.

pub mod conversations;
pub mod details;
pub mod logs;

pub use conversations::ConversationsPanel;
pub use details::{ActivityPanel, DetailsPanel};
pub use logs::LogsPanel;
