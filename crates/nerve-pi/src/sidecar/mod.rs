//! The Node sidecar: framing, messages and the process.
//!
//! The protocol is `crates/nerve-pi/sidecar/protocol/schema.json`.

mod environment;
pub mod frame;
pub mod protocol;
mod supervisor;

pub use environment::{dev_bench_enabled, spawn_environment};
pub use supervisor::{
    Call, CallError, EventStream, HostFuture, LoginEvent, Sidecar, SidecarConfig, SidecarHost,
    Timeouts,
};
