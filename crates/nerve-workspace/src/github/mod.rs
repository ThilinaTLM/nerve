//! GitHub over HTTP, with the token of `gh`.

pub mod api;
pub mod budget;
pub mod mappers;
pub mod parsers;
pub mod queries;
pub mod raw;
pub mod reference;

#[cfg(test)]
#[path = "tests/server.rs"]
pub(crate) mod test_server;
