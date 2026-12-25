//! What a git operation fails with, before it becomes a wire error.

use nerve_git::cli::{GitError, GitWorkflowError, SafeFailure, safe_git_failure};
use nerve_git::git::{ErrorDetail, ErrorKind};

use crate::ServiceError;

#[derive(Clone, Debug, thiserror::Error)]
pub enum Error {
    /// The CLI, the lanes and refused workflows.
    #[error(transparent)]
    Git(#[from] GitError),
    #[error(transparent)]
    Read(#[from] ErrorDetail),
    #[error(transparent)]
    Service(#[from] ServiceError),
}

impl Error {
    pub fn workflow(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self::Git(GitWorkflowError::new(status, code, message).into())
    }

    pub fn is_cancelled(&self) -> bool {
        match self {
            Self::Git(error) => *error == GitError::Cancelled,
            Self::Read(error) => error.category == ErrorKind::Cancelled,
            Self::Service(_) => false,
        }
    }

    /// What Activity may show.
    pub fn safe(&self) -> SafeFailure {
        match self {
            Self::Git(error) => safe_git_failure(error),
            _ if self.is_cancelled() => safe_git_failure(&GitError::Cancelled),
            _ => safe_git_failure(&GitError::Other(String::new())),
        }
    }

    /// The status and code of a refusal; everything else is internal.
    pub fn into_service(self) -> ServiceError {
        match self {
            Self::Service(error) => error,
            Self::Git(GitError::Workflow(error)) => {
                ServiceError::new(error.status, error.code, error.message)
            }
            other => ServiceError::internal(other.to_string()),
        }
    }
}

impl From<Error> for ServiceError {
    fn from(error: Error) -> Self {
        error.into_service()
    }
}
