//! The panels the docks can hold.

pub mod conversation_dialogs;
pub mod conversations;
pub mod extension;
pub mod files;
pub mod git;
pub mod issues;
pub mod launches;
pub mod notes;
pub mod pull_requests;
pub mod search;

pub use conversations::ConversationsPanel;
pub use files::FilesPanel;
pub use git::GitPanel;
pub use issues::IssuesPanel;
pub use launches::LaunchesPanel;
pub use notes::NotesPanel;
pub use pull_requests::PullRequestsPanel;
pub use search::{SearchPanel, SearchPanelEvent};
