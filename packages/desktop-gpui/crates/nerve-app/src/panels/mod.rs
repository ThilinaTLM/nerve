//! The panels the docks can hold.

pub mod conversation_dialogs;
pub mod conversations;
pub mod files;
pub mod git;
pub mod placeholders;

pub use conversations::ConversationsPanel;
pub use files::FilesPanel;
pub use git::GitPanel;
pub use placeholders::{LaunchesPanel, NotesPanel, PullRequestsPanel, SearchPanel};
