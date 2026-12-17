//! The panels the docks can hold.

pub mod conversations;
pub mod placeholders;

pub use conversations::ConversationsPanel;
pub use placeholders::{
    FilesPanel, GitPanel, LaunchesPanel, NotesPanel, PullRequestsPanel, SearchPanel,
};
