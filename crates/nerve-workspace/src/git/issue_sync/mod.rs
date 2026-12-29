//! The open issues of GitHub repositories, held in memory and polled while
//! somebody looks. One snapshot per repository (`host/owner/name`) serves the
//! issue views and the `@` suggestions. Simpler than pull request sync, as an
//! issue has no checks, branch or expected successor.

mod service;
mod source;

pub use service::{IssueSync, Suggested};
pub use source::IssueSource;

#[cfg(test)]
#[path = "tests/service.rs"]
mod tests;
