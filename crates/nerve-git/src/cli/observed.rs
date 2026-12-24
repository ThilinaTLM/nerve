//! `git`/`gh` inside the repository lane, with a completion observation.

use std::path::Path;
use std::time::Duration;

use tokio::time::Instant;

use super::{CommandOptions, CommandOutput, GitError, Program, run_command};
use crate::lanes::{GitCtx, GitLanes};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandObservation {
    pub program: Program,
    /// The verb only: arguments may hold URLs or paths.
    pub command: String,
    pub cwd: String,
    pub duration: Duration,
    pub succeeded: bool,
}

/// The position of the verb behind global options.
fn verb_index(args: &[String]) -> usize {
    let mut index = 0;
    while let Some(option) = args.get(index).filter(|arg| arg.starts_with('-')) {
        index += 1;
        if matches!(option.as_str(), "-c" | "-C" | "--git-dir" | "--work-tree") {
            index += 1;
        }
    }
    index
}

/// Network verbs report progress; `options.network` and the workflow's deadline
/// are filled in here. `clone` and `init` take the destination's creation lane.
#[allow(clippy::too_many_arguments)]
pub async fn run_observed(
    lanes: &GitLanes,
    ctx: &GitCtx,
    observe: &(dyn Fn(CommandObservation) + Send + Sync),
    program: Program,
    cwd: &Path,
    args: &[String],
    mut options: CommandOptions,
) -> Result<CommandOutput, GitError> {
    let started = Instant::now();
    let index = verb_index(args);
    let verb = args.get(index).map(String::as_str);
    let git = program == Program::Git;
    let network = git && matches!(verb, Some("fetch" | "pull" | "push" | "clone"));
    let mut command_args = args.to_vec();
    if network && !args.iter().any(|arg| arg == "--progress") {
        command_args.insert(index + 1, "--progress".to_string());
    }
    options.network = network;
    options.deadline = options.deadline.or(ctx.deadline);
    let execute = async |inner: GitCtx| {
        let progress = inner.progress.clone();
        run_command(
            program,
            cwd,
            &command_args,
            &options,
            &inner.cancel,
            progress.as_deref(),
        )
        .await
    };
    let result = if git && matches!(verb, Some("init" | "clone")) {
        // Creation reserves the real parent plus basename before .git exists.
        let destination = cwd.join(args.last().map_or(".", String::as_str));
        lanes
            .in_creation_lane(ctx, &destination, network, execute)
            .await
    } else if git {
        lanes.in_lane(ctx, cwd, network, execute).await
    } else {
        execute(ctx.clone()).await
    };
    let command = match args.first().map(String::as_str) {
        Some("--no-optional-locks") => args.get(1),
        _ => args.first(),
    };
    observe(CommandObservation {
        program,
        command: command.map_or_else(|| "unknown".to_string(), Clone::clone),
        cwd: cwd.to_string_lossy().into_owned(),
        duration: started.elapsed(),
        succeeded: result.is_ok(),
    });
    result
}

#[cfg(test)]
#[path = "tests/observed.rs"]
mod tests;
