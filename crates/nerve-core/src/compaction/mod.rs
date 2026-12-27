//! Compaction: the operation the client watches, and how a summary is planned and written.

pub mod operations;
pub mod plan;
pub mod policy;
mod prompts;
mod run;
pub mod summary;

pub(crate) use policy::should_compact;
