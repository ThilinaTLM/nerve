//! Opening a project in an external editor or terminal.

#[cfg(windows)]
mod console_window;
mod editors;
mod terminals;

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;

use nerve_contracts::paths::{ProjectPathError, ProjectPathOptions, parse_project_relative};
use nerve_process::executable::{Environment, Locator, executable_environment, locate};
use tokio::process::Command;

use crate::ServiceError;
use crate::files::{is_inside, resolve};
use crate::ports::Projects;

pub use editors::ProjectEditors;
pub use terminals::ProjectTerminals;

fn environment() -> Environment {
    std::env::vars_os()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

fn find(command: &str) -> Option<PathBuf> {
    let locator = Locator {
        env: environment(),
        cwd: std::env::current_dir().unwrap_or_default(),
        ..Locator::default()
    };
    locate(command, &locator)
}

/// A program to start.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Launch {
    program: PathBuf,
    args: Vec<String>,
    directory: Option<PathBuf>,
    /// A console program that the user types into, in a window of its own.
    console: bool,
}

type Find = Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

/// What the services ask of the computer.
#[derive(Clone)]
struct System {
    /// `linux`, `macos` or `windows`.
    os: &'static str,
    /// Blocking.
    find: Find,
    start: Arc<dyn Fn(Launch) -> Result<(), String> + Send + Sync>,
}

impl System {
    fn real() -> Self {
        Self {
            os: std::env::consts::OS,
            find: Arc::new(find),
            start: Arc::new(start),
        }
    }

    async fn find(&self, command: String) -> Option<PathBuf> {
        let find = self.find.clone();
        tokio::task::spawn_blocking(move || find(&command))
            .await
            .ok()
            .flatten()
    }
}

/// Starts `program` on its own, so that it outlives the daemon.
fn start(launch: Launch) -> Result<(), String> {
    let Launch {
        program,
        args,
        directory,
        console,
    } = launch;
    let program = program.as_path();
    // The standard library always passes handles on, here those of the daemon,
    // so a program in a new console is started through the system call.
    #[cfg(windows)]
    if console {
        return console_window::open(program, &args, directory.as_deref())
            .map_err(|error| error.to_string());
    }
    #[cfg(not(windows))]
    let _ = console;
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .envs(executable_environment(program, environment()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    #[cfg(unix)]
    {
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Not `DETACHED_PROCESS`: a script such as `code.cmd` would then open a
        // window for each console program it runs.
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|error| {
        let program = program.display();
        match error.kind() {
            std::io::ErrorKind::NotFound => format!("spawn {program} ENOENT"),
            std::io::ErrorKind::PermissionDenied => format!("spawn {program} EACCES"),
            _ => error.to_string(),
        }
    })?;
    // Reaps the child when it ends.
    tokio::spawn(async move { child.wait().await });
    Ok(())
}

fn invalid(message: &str) -> ServiceError {
    ServiceError::new(400, "INVALID_PROJECT_PATH", message)
}

async fn canonical(path: PathBuf) -> Result<PathBuf, ServiceError> {
    tokio::fs::canonicalize(&path)
        .await
        .map(nerve_compat::path::plain)
        .map_err(|_| {
            ServiceError::new(
                404,
                "PROJECT_PATH_NOT_FOUND",
                format!("Project launch path not found: {}", path.display()),
            )
        })
}

fn project(
    projects: &Arc<dyn Projects>,
    project_id: &str,
) -> Result<(String, PathBuf), ServiceError> {
    projects
        .get(project_id)
        .map(|project| (project.id, PathBuf::from(project.directory)))
        .ok_or_else(|| ServiceError::internal(format!("Project not found: {project_id}")))
}

/// The real path of `raw` below the project directory.
async fn launch_target(directory: PathBuf, raw: Option<&str>) -> Result<PathBuf, ServiceError> {
    let root = canonical(directory).await?;
    let relative = match raw {
        None => String::new(),
        Some(raw) => {
            parse_project_relative(nerve_compat::text::trim(raw), ProjectPathOptions::default())
                .map_err(|error| match error {
                    ProjectPathError::Empty
                    | ProjectPathError::Nul
                    | ProjectPathError::Absolute => {
                        invalid("Project launch path must be relative.")
                    }
                    _ => invalid("Project launch path contains an invalid segment."),
                })?
        }
    };
    let lexical = if relative.is_empty() {
        root.clone()
    } else {
        resolve(&root, &relative)
    };
    let escapes = || invalid("Project launch path escapes the project root.");
    if !is_inside(&root, &lexical) {
        return Err(escapes());
    }
    let target = canonical(lexical).await?;
    if !is_inside(&root, &target) {
        return Err(escapes());
    }
    Ok(target)
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
