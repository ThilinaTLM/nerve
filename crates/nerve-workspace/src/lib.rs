//! The services behind the workbench panels. The traits this crate calls are in
//! [`ports`]; `nerve-server` connects them to the other crates.
//!
//! Locks a database job may take: none.

pub mod activity;
pub mod badges;
pub mod completions;
pub mod desktop;
pub mod error;
pub mod files;
pub mod git;
pub mod github;
pub mod handlers;
pub mod jobs;
pub mod launches;
pub mod maintenance;
pub mod monitoring;
pub mod notes;
pub mod packs;
pub mod ports;
pub mod preview;
pub mod process_host;
pub mod projects;
pub mod storage;
pub mod suggestions;
pub mod templates;
pub mod voice;

pub use error::ServiceError;

#[cfg(test)]
#[path = "tests/fake_projects.rs"]
pub(crate) mod fake_projects;
