//! Contained child processes. A child starts inside its containment boundary (process
//! group, delegated cgroup or Windows Job), has no stdin, and delivers bounded output.

mod handle;
mod manager;
mod model;
mod output;
pub mod platform;
mod policy;

pub use handle::{
    ManagedProcess, OutputChunk, ProcessClosed, ProcessExit, SpawnError, SpawnSpec, spawn,
};
pub use model::{
    Containment, EnforcementEntry, ExitReason, InspectionEvidence, InspectionResult,
    MEMORY_LIMIT_NOTICE, ManagedTarget, TerminationMethod, TerminationResult,
};
pub use output::{OutputStats, OutputStream};
pub use platform::{
    TcpListenerInfo, inspect, inspect_tcp_listeners, terminate, terminate_tcp_listener,
};
pub use policy::{RequestedOutputPolicy, RequestedPolicy};

pub(crate) use output::{IngestResult, OutputDrain, OutputQueue};
pub(crate) use policy::{EnforcementMode, OutputOverflow, OutputPolicy, ResourcePolicy};
