//! The host of extension code: every extension is a definition and a bundle that runs in
//! QuickJS, and what the bundle asks for goes through here.

mod builtins;
pub mod credentials;
pub mod crypto;
mod definition;
mod error;
mod platforms;
mod ports;
pub mod store;
mod wire;

pub use builtins::builtins;
pub use credentials::SandboxCredentials;
pub use definition::{DocData, Extension, NamespaceData, Permissions, Requires, ToolData};
pub use platforms::{kinds_for_use, narrow_origins, origin_covers};
pub use ports::*;
pub use error::{ErrorCode, ExtensionError};
