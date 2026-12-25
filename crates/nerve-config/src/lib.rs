//! Nerve's configuration: scoped settings documents, agent configuration and profiles,
//! trust, permission configuration, skills and the system prompt.
//!
//! The crate depends on neither the engine nor the tools. What it needs from them is in
//! [`ports`]; `nerve-server` holds those adapters and the adapters of the engine's traits.
//!
//! Locks a database job may take, and therefore never held while waiting for the database:
//! the trust mirror ([`trust`]) and the generation counters ([`fence`]).

pub mod agent;
pub mod capture;
pub mod error;
pub mod extensions;
pub mod fence;
pub mod home;
mod ids;
pub mod paths;
pub mod permissions;
pub mod ports;
pub mod project;
pub mod prompt;
pub mod resources;
pub mod review;
pub mod schema;
pub mod skills;
pub mod store;
pub mod trust;

pub use error::{ConfigError, Result};
pub use fence::{Counter, Fence};
