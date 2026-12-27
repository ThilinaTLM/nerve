use std::sync::LazyLock;

use regex::Regex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureCategory {
    LocalChanges,
    UntrackedFiles,
    UnmergedFiles,
    NonFastForward,
    BranchNotMerged,
    Timeout,
    SshRefused,
}

impl FailureCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LocalChanges => "local-changes",
            Self::UntrackedFiles => "untracked-files",
            Self::UnmergedFiles => "unmerged-files",
            Self::NonFastForward => "non-fast-forward",
            Self::BranchNotMerged => "branch-not-merged",
            Self::Timeout => "timeout",
            Self::SshRefused => "ssh-refused",
        }
    }

    /// Text for Activity: fixed, so nothing from stderr reaches it.
    fn message(self) -> &'static str {
        match self {
            Self::LocalChanges => {
                "Commit or stash your local changes before retrying; Git would overwrite them."
            }
            Self::UntrackedFiles => {
                "Move or stash untracked files before retrying; Git would overwrite them."
            }
            Self::UnmergedFiles => "Resolve the existing merge conflicts before retrying.",
            Self::NonFastForward => {
                "The branches have diverged. Merge or rebase the changes before retrying."
            }
            Self::BranchNotMerged => {
                "This branch has unmerged changes. Merge or preserve them before deleting it."
            }
            Self::Timeout => "Git operation timed out. Check connectivity and retry.",
            Self::SshRefused => {
                "SSH could not sign in. Add your key to ssh-agent, or connect once with ssh in a terminal to accept the host, then retry."
            }
        }
    }

    /// Only known Git diagnostics are classified.
    fn of(stderr: &str) -> Option<Self> {
        static PATTERNS: LazyLock<Vec<(FailureCategory, Regex)>> = LazyLock::new(|| {
            [
                (
                    FailureCategory::LocalChanges,
                    r"(?m)^error: Your local changes to the following files would be overwritten by (?:checkout|merge):\r?$",
                ),
                (
                    FailureCategory::UntrackedFiles,
                    r"(?m)^error: The following untracked working tree files would be overwritten by (?:checkout|merge):\r?$",
                ),
                (
                    FailureCategory::UnmergedFiles,
                    r"(?m)^(?:error: you need to resolve your current index first|error: (?:Pulling|Merging) is not possible because you have unmerged files\.)\r?$",
                ),
                (
                    FailureCategory::NonFastForward,
                    r"(?m)^fatal: Not possible to fast-forward, aborting\.\r?$",
                ),
                (
                    FailureCategory::BranchNotMerged,
                    r"(?m)^error: [Bb]ranch '.+' is not fully merged\.\r?$",
                ),
                (
                    FailureCategory::SshRefused,
                    r"(?m)(?:^Host key verification failed\.|: Permission denied \((?:publickey|password|keyboard-interactive)[a-z,-]*\)\.)\r?$",
                ),
            ]
            .into_iter()
            .filter_map(|(category, pattern)| Some((category, Regex::new(pattern).ok()?)))
            .collect()
        });
        PATTERNS
            .iter()
            .find(|(_, pattern)| pattern.is_match(stderr))
            .map(|(category, _)| *category)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCommandError {
    pub command: String,
    pub code: Option<i32>,
    pub stderr: String,
    pub stdout: String,
    pub category: Option<FailureCategory>,
}

impl GitCommandError {
    pub fn new(command: &str, code: Option<i32>, stderr: String, stdout: String) -> Self {
        let category = FailureCategory::of(&stderr);
        Self {
            command: command.to_string(),
            code,
            stderr,
            stdout,
            category,
        }
    }
}

impl std::fmt::Display for GitCommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let stderr = nerve_compat::text::trim(&self.stderr);
        if stderr.is_empty() {
            write!(f, "{} failed", self.command)
        } else {
            f.write_str(stderr)
        }
    }
}

impl std::error::Error for GitCommandError {}

/// A refusal of a workflow with its wire status and code.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct GitWorkflowError {
    pub status: u16,
    pub code: String,
    pub message: String,
    pub cause: Option<Box<GitCommandError>>,
}

impl GitWorkflowError {
    pub fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.to_string(),
            message: message.into(),
            cause: None,
        }
    }

    pub fn caused_by(mut self, cause: GitCommandError) -> Self {
        self.cause = Some(Box::new(cause));
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GitError {
    /// Never a Git failure: Activity shows "cancelled".
    #[error("Git operation cancelled")]
    Cancelled,
    #[error("Git operation admission is full")]
    AdmissionFull,
    #[error("Git operation queue is full")]
    QueueFull,
    #[error(transparent)]
    Command(#[from] Box<GitCommandError>),
    #[error(transparent)]
    Workflow(#[from] GitWorkflowError),
    #[error("{0}")]
    Other(String),
}

impl From<GitCommandError> for GitError {
    fn from(error: GitCommandError) -> Self {
        Self::Command(Box::new(error))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeFailure {
    pub category: String,
    pub message: &'static str,
}

fn safe(category: &str, message: &'static str) -> SafeFailure {
    SafeFailure {
        category: category.to_string(),
        message,
    }
}

fn workflow_message(code: &str) -> Option<&'static str> {
    Some(match code {
        "GIT_INVALID_BRANCH_NAME" => "Choose a valid Git branch name and retry.",
        "GIT_BRANCH_NOT_FOUND" => "The branch no longer exists. Refresh the branch list and retry.",
        "GIT_REMOTE_BRANCH_DELETE_UNSUPPORTED" => "Only local branches can be deleted here.",
        "GIT_CURRENT_BRANCH_DELETE" => {
            "Switch to another branch before deleting the current branch."
        }
        "GIT_BASE_BRANCH_DELETE" => "The repository's base branch cannot be deleted here.",
        "GIT_DETACHED_HEAD" => "Switch to a branch before retrying this operation.",
        "GIT_NO_REMOTE" => "Configure a remote for this repository before retrying.",
        "GIT_NO_UPSTREAM" => "Configure an upstream tracking branch before retrying.",
        _ => return None,
    })
}

const UNKNOWN: &str = "Git operation failed. Check repository state, authentication and connectivity before retrying.";

fn command_failure(error: &GitCommandError) -> SafeFailure {
    match error.category {
        Some(category) => safe(category.as_str(), category.message()),
        None => safe("git", UNKNOWN),
    }
}

/// What Activity may show: CLI output, URLs, hook and credential-helper messages
/// never pass.
pub fn safe_git_failure(error: &GitError) -> SafeFailure {
    match error {
        GitError::AdmissionFull | GitError::QueueFull => safe(
            "capacity",
            "Git operation queue is full. Retry after other operations finish.",
        ),
        GitError::Cancelled => safe(
            "cancelled",
            "Git operation cancelled. Remote updates may already have completed.",
        ),
        GitError::Command(error) => command_failure(error),
        GitError::Workflow(error) => match (&error.cause, workflow_message(&error.code)) {
            (Some(cause), _) => command_failure(cause),
            (None, Some(message)) => safe(&error.code, message),
            (None, None) => safe("git", UNKNOWN),
        },
        GitError::Other(_) => safe("git", UNKNOWN),
    }
}
