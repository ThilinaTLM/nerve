//! The host of extension code: every extension is a definition and a bundle that runs in
//! QuickJS, and what the bundle asks for goes through here.

mod availability;
mod builtins;
mod code;
mod context;
pub mod credentials;
pub mod crypto;
mod declarations;
mod definition;
mod error;
mod http;
mod models;
mod platforms;
mod ports;
mod session;
pub mod store;
mod tools;
mod wire;

pub use availability::{Derived, ExtensionState, derive};
pub use builtins::builtins;
pub(crate) use context::Context;
pub use context::{CallName, Progress};
pub use credentials::SandboxCredentials;
pub use declarations::{quick_script_definition, tool_definition};
pub use definition::{DocData, Extension, NamespaceData, Permissions, Requires, ToolData};
pub use error::{ErrorCode, ExtensionError};
pub use models::image_artifact_name;
pub use platforms::{kinds_for_use, narrow_origins, origin_covers};
pub use ports::*;
pub use session::{ExtensionSession, namespaces};
pub use tools::{risk_of, run_tool, view_of};
