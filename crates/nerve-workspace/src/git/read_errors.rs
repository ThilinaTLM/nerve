//! A repository read failure as the user sees it: category text and, from native
//! readers only, the reader's diagnostic. CLI output never becomes `detail`.

use nerve_compat::{text::trim, utf16};
use nerve_contracts::GitProjectReadError;
use nerve_git::git::ErrorDetail;

use super::Error;

const GENERIC: &str = "Repository could not be read.";
const CORRUPT: &str = "Repository data looks corrupt or unsupported.";

fn message(category: &str) -> &'static str {
    match category {
        "corrupt" | "unsupported" | "invalid_input" => CORRUPT,
        "not_repository" => "The folder is no longer a Git repository.",
        "not_found" => "The repository folder was not found.",
        "io" => "The repository files could not be read.",
        "limit_exceeded" => "Git reads are busy. Nerve will retry.",
        "read" => "Repository metadata could not be read.",
        _ => GENERIC,
    }
}

/// Categories the next read normally clears by itself: no notice for these.
pub fn is_transient_read_error(category: &str) -> bool {
    matches!(
        category,
        "cancelled" | "limit_exceeded" | "isolation_required"
    )
}

fn build(repo: &str, category: &str, detail: Option<&str>, retryable: bool) -> GitProjectReadError {
    let detail = detail
        .map(|detail| utf16::slice(trim(detail), 0, Some(1000)))
        .filter(|detail| !detail.is_empty() && detail != GENERIC);
    GitProjectReadError {
        repo: repo.to_string(),
        category: category.to_string(),
        message: message(category).to_string(),
        detail,
        retryable,
    }
}

pub fn read_error(repo: &str, error: &ErrorDetail) -> GitProjectReadError {
    build(
        repo,
        error.category.as_str(),
        Some(&error.message),
        error.retryable,
    )
}

/// The metadata of a readable repository could not be read.
pub fn summary_error(repo: &str) -> GitProjectReadError {
    build(repo, "read", None, true)
}

/// From a thrown error: only native reader errors carry a category.
pub fn read_error_from(repo: &str, error: &Error) -> GitProjectReadError {
    match error {
        Error::Read(detail) => read_error(repo, detail),
        _ => build(repo, "internal", None, true),
    }
}

#[cfg(test)]
#[path = "tests/read_errors.rs"]
mod tests;
