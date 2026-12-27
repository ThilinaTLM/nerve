//! Contained child processes. A child starts inside its containment boundary (process
//! group, delegated cgroup or Windows Job), has no stdin, and delivers bounded output.

mod handle;
mod manager;
mod model;
mod output;
pub mod platform;
mod policy;
mod registry;

pub use handle::{
    ManagedProcess, OutputChunk, ProcessClosed, ProcessExit, SpawnError, SpawnSpec, spawn,
};
pub use model::{
    Containment, EnforcementEntry, ExitReason, InspectionEvidence, InspectionResult, ManagedTarget,
    TerminationMethod, TerminationResult,
};
pub use output::{OutputStats, OutputStream};
pub use platform::{
    TcpListenerInfo, inspect, inspect_tcp_listeners, terminate, terminate_tcp_listener,
};
pub use policy::{RequestedOutputPolicy, RequestedPolicy};
/// The daemon-wide limit on live processes. Set it once, before the first spawn.
pub use registry::configure as set_max_active_processes;

pub(crate) use output::{IngestResult, OutputDrain, OutputQueue};
pub(crate) use policy::{EnforcementMode, OutputOverflow, OutputPolicy, ResourcePolicy};
pub(crate) use registry::ActivePermit;
