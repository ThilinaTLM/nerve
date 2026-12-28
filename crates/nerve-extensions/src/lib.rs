//! Extensions, MCP and `quick_script`: what a model can reach beyond the built-in tools.
//!
//! What the crate needs from other areas is in traits; `nerve-server` holds the adapters.
//!
//! No lock here is held across an `await` or while waiting for another crate.

pub mod catalog;
pub mod engine;
pub mod host;
pub mod imagegen;
pub mod mcp;
pub mod personal;
pub mod quick;
pub mod runtime;
mod scanner;
pub mod script;

pub use scanner::{RegistrySource, Scanner};
