//! Managed-process host setup and what this platform supports.

use crate::process::platform;

pub use platform::{ManagedProcessHostStatus, initialize_managed_process_host};

pub struct RuntimeCapabilities {
    /// `linux`, `macos` or `windows`.
    pub platform: &'static str,
    pub capabilities: Vec<String>,
}

pub fn runtime_capabilities() -> RuntimeCapabilities {
    RuntimeCapabilities {
        platform: std::env::consts::OS,
        capabilities: platform::capabilities(),
    }
}
