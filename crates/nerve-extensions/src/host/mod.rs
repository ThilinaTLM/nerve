//! The host of extension code: every extension is a definition and a bundle that runs in
//! QuickJS, and what the bundle asks for goes through here.

pub mod credentials;
pub mod crypto;
mod error;
mod wire;

pub use credentials::SandboxCredentials;
pub use error::{ErrorCode, ExtensionError};
