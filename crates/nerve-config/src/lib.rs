//! Nerve's configuration: scoped settings documents, agent configuration and profiles,
//! trust, permission configuration, skills and the system prompt.
//!
//! The crate depends on neither the engine nor the tools. What it needs from them is in
//! [`ports`]; `nerve-server` holds those adapters and the adapters of the engine's traits.
//!
//! Locks a database job may take, and therefore never held while waiting for the database:
//! the trust mirror ([`trust`]) and the generation counters ([`fence`]).

pub mod agent;
pub mod extensions;
pub mod fence;
pub mod ports;
pub mod schema;

pub use fence::{Counter, Fence};
