//! The user's `git` and `gh` binaries: mutations and network go through them, so
//! hooks, credential helpers, signing and filters work as they do in a terminal.

mod command;
mod errors;
mod observed;
mod progress;
mod remotes;

pub use command::{
    COMMAND_TIMEOUT, CommandOptions, CommandOutput, MAX_BUFFER, NETWORK_DEADLINE,
    NETWORK_INACTIVITY, Program, TERMINATION_GRACE, run_command,
};
pub(crate) use command::{KillOnDrop, policy};
pub use errors::{
    FailureCategory, GitCommandError, GitError, GitWorkflowError, SafeFailure, safe_git_failure,
};
pub use observed::{CommandObservation, run_observed};
pub use progress::{GitProgress, ProgressParser};
pub use remotes::remote_urls;
