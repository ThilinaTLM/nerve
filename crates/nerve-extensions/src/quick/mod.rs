//! `quick_script`: the SDK registry, discovery and the executor.

mod args;
mod description;
mod discovery;
mod dts;
mod error;
mod executor;
mod libraries;
pub(crate) mod limits;
mod method;
mod prelude;
mod registry;
pub(crate) mod report;

pub use args::{close_matches, non_empty_string, parse_options};
pub use description::description;
pub use error::{HostErrorCode, SdkError};
pub(crate) use executor::check_declared_risk;
pub use executor::{
    Executor, MAX_CODE_CHARS, NestedAuthorizer, NestedRequest, ScriptArguments, ScriptInput,
    ScriptResult, ToolFailure,
};
pub use libraries::LibrarySources;
pub use limits::render_limits;
pub use method::{
    ArtifactReport, Availability, Changes, DirectCheck, EditDetail, Handler, NestedCheck,
    OperationCheck, PreparedCall, RunEnv, RunHost,
};
pub use registry::{
    Callable, DocTopic, ExtensionNamespace, MethodSpec, Namespace, NamespaceConfiguration,
    Registry, Scan, SdkMethod,
};

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
