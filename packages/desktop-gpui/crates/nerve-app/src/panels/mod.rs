//! The panels the docks can hold.

pub mod conversation_dialogs;
pub mod conversations;
pub mod files;
pub mod git;
pub mod launches;
pub mod placeholders;

pub use conversations::ConversationsPanel;
pub use files::FilesPanel;
pub use git::GitPanel;
pub use launches::LaunchesPanel;
pub use placeholders::{NotesPanel, PullRequestsPanel, SearchPanel};
