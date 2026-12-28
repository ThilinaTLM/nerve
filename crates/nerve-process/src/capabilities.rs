//! Managed-process host setup and what this platform supports.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::process::platform;

pub use platform::ManagedProcessHostStatus;

static HARD_LIMITS: AtomicBool = AtomicBool::new(false);

/// Prepares containment once at startup. All low-priority commands together get
/// `command_memory_bytes`, where the platform can limit a group of process trees.
pub fn initialize_managed_process_host(
    delegated_scope: bool,
    allow_uncontained: bool,
    command_memory_bytes: u64,
) -> Result<ManagedProcessHostStatus, String> {
    let status = platform::initialize_managed_process_host(
        delegated_scope,
        allow_uncontained,
        command_memory_bytes,
    )?;
    HARD_LIMITS.store(status.hard_limits_available, Ordering::Release);
    Ok(status)
}

/// The enforcement mode a spawn may ask for on this host.
pub fn managed_process_enforcement() -> &'static str {
    if HARD_LIMITS.load(Ordering::Acquire) {
        "required"
    } else {
        "best-effort"
    }
}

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
