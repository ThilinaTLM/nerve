//! Models and accounts: pi-ai runs in a Node sidecar (`js/pi-sidecar`); credentials and
//! accounts are handled here.
//!
//! Plan: `docs/proposals/rust-migration/areas/06-models-accounts.md`.
//!
//! Locks a database job may take, and therefore never held while waiting for `Db`: none.
//! The account locks of the vault are held across database jobs; no job takes them.

pub mod accounts;
pub mod catalog;
pub mod credentials;
pub mod effects;
pub mod home_copy;
pub mod hosts;
mod ids;
pub mod images;
pub mod models;
pub mod operations;
pub mod ports;
pub mod provider_catalog;
pub mod sidecar;
pub mod signin;
pub mod usage;

#[cfg(test)]
#[path = "tests/support.rs"]
mod test_support;

#[cfg(test)]
#[path = "tests/live.rs"]
mod live;
