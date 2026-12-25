//! Agent configuration: the resolver, sparse documents, profiles and the service.

pub mod documents;
pub mod normalize;
pub mod profiles;
pub mod resolve;
pub mod resources;
pub mod service;
pub mod settings;
pub mod summary;
#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
#[path = "tests/resolve.rs"]
mod tests;
