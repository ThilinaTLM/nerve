mod manager;
mod model;
mod output;
pub mod platform;
mod policy;
mod registry;

pub use manager::{ManagedProcess, ManagedProcessEvents, SpawnOptions, spawn};
pub use model::{
    Containment, EnforcementEntry, ExitReason, InspectionResult, ManagedTarget, TerminationMethod,
    TerminationResult,
};
pub use output::{IngestResult, OutputDrain, OutputQueue, OutputStats, OutputStream};
pub use policy::{
    EnforcementMode, OutputOverflow, OutputPolicy, RequestedOutputPolicy, RequestedPolicy,
    ResourcePolicy,
};
pub use registry::{ActivePermit, configure as configure_registry};
