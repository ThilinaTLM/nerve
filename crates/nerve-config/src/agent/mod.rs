//! Agent configuration: the resolver, sparse documents, profiles and the service.

pub mod normalize;
pub mod resolve;
pub mod settings;

#[cfg(test)]
#[path = "tests/resolve.rs"]
mod tests;
