//! The services behind the workbench panels. The traits this crate calls are in
//! [`ports`]; `nerve-server` connects them to the other crates.
//!
//! Locks a database job may take: none.

pub mod activity;
pub mod desktop;
pub mod error;
pub mod git;
pub mod github;
pub mod launches;
pub mod monitoring;
pub mod packs;
pub mod ports;
pub mod process_host;
pub mod usage;
pub mod voice;

pub use error::ServiceError;
