//! Launches: the user's long-running commands.

mod definitions;
mod listening;
pub mod logs;
mod readiness;
mod service;
mod system;
mod working_directory;

mod agent;
mod config;
mod runs;

pub use agent::LaunchAgent;
pub use config::ProjectDefinitionFiles;
pub use runs::{LaunchCaller, LaunchRuns, Prepared, StartTarget, definition_name, run_name};

pub use definitions::{
    DEFINITIONS_LEGACY_PATH, DEFINITIONS_PATH, DEFINITIONS_VERSION, DefinitionFiles, FileChange,
    FileProblem, LaunchDefinitions, catalog_revision, empty_file, migrate_v1,
};
pub use service::{
    CancelOptions, LaunchInput, LaunchOutcome, Launches, LaunchesDependencies, PortConflict,
};
pub use system::{
    LaunchProcess, LaunchSystem, NativeLaunchSystem, ProcessExit, ShellPath, SpawnRequest,
    SpawnedLaunch,
};
pub use working_directory::resolve_launch_working_directory;

use nerve_contracts::LaunchStatus;

pub fn is_terminal(status: LaunchStatus) -> bool {
    matches!(
        status,
        LaunchStatus::Completed
            | LaunchStatus::Failed
            | LaunchStatus::TimedOut
            | LaunchStatus::Cancelled
    )
}
