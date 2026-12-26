//! Agent configuration: the resolver, sparse documents, profiles and the service.

pub mod creation;
pub mod documents;
pub mod normalize;
pub mod operations;
pub mod profiles;
pub mod repair;
pub mod resolve;
pub mod resources;
pub mod service;
pub mod settings;
pub mod summary;
#[cfg(test)]
pub(crate) mod testing;
pub mod transitions;
pub mod views;

pub use service::{AgentService, Effective};

#[cfg(test)]
#[path = "tests/resolve.rs"]
mod tests;
