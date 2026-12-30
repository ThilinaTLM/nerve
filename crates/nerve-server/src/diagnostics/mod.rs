//! What the daemon records about itself.

pub mod crash;
pub(crate) mod ids;
pub mod logging;
pub mod report;
pub mod startup;
#[cfg(target_os = "macos")]
mod usage;
