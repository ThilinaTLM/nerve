//! The terminal application of this computer.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nerve_contracts::{ExternalTerminalStatus, ExternalTerminalStatusSource as Source};
use nerve_contracts::{OpenProjectInTerminalRequest, OpenProjectInTerminalResponse};

use super::{Launch, System, launch_target, project};
use crate::ServiceError;
use crate::ports::Projects;

const LINUX_TERMINALS: [&str; 13] = [
    "xdg-terminal-exec",
    "x-terminal-emulator",
    "kgx",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "mate-terminal",
    "tilix",
    "kitty",
    "alacritty",
    "wezterm",
    "foot",
    "xterm",
];

#[derive(Clone)]
struct Launcher {
    source: Source,
    executable: String,
    program: PathBuf,
    args: &'static [&'static str],
    /// The directory is an argument as well as the working directory.
    directory_argument: bool,
    /// See [`Launch::console`].
    console: bool,
}

async fn discover(system: &System) -> Option<Launcher> {
    if system.os == "windows" {
        // Windows Terminal reads `;` in an argument as the next command, so the
        // folder is its working directory and never part of the command line.
        if let Some(path) = system.find("wt".into()).await {
            return Some(Launcher {
                source: Source::Path,
                executable: path.to_string_lossy().into_owned(),
                program: path,
                args: &["-d", "."],
                directory_argument: false,
                console: false,
            });
        }
        let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
        return Some(Launcher {
            source: Source::System,
            program: PathBuf::from(&comspec),
            executable: comspec,
            args: &["/K"],
            directory_argument: false,
            console: true,
        });
    }
    if system.os == "macos" {
        let path = system.find("/usr/bin/open".into()).await?;
        return Some(Launcher {
            source: Source::System,
            executable: path.to_string_lossy().into_owned(),
            program: path,
            args: &["-a", "Terminal"],
            directory_argument: true,
            console: false,
        });
    }
    if system.os != "linux" {
        return None;
    }
    for command in LINUX_TERMINALS {
        let Some(path) = system.find(command.into()).await else {
            continue;
        };
        return Some(Launcher {
            source: if matches!(command, "xdg-terminal-exec" | "x-terminal-emulator") {
                Source::Path
            } else {
                Source::KnownPath
            },
            executable: path.to_string_lossy().into_owned(),
            program: path,
            args: &[],
            directory_argument: false,
            console: false,
        });
    }
    None
}

fn status(launcher: Option<&Launcher>) -> ExternalTerminalStatus {
    ExternalTerminalStatus {
        available: launcher.is_some(),
        source: launcher.map(|launcher| launcher.source),
        executable: launcher.map(|launcher| launcher.executable.clone()),
        error: launcher
            .is_none()
            .then(|| "Supported terminal launcher not found.".to_string()),
    }
}

#[derive(Clone)]
pub struct ProjectTerminals {
    projects: Arc<dyn Projects>,
    system: System,
    launcher: Arc<Mutex<Option<Launcher>>>,
}

impl ProjectTerminals {
    pub fn new(projects: Arc<dyn Projects>) -> Self {
        Self::on(projects, System::real())
    }

    pub(super) fn on(projects: Arc<dyn Projects>, system: System) -> Self {
        Self {
            projects,
            system,
            launcher: Arc::default(),
        }
    }

    fn launcher(&self) -> MutexGuard<'_, Option<Launcher>> {
        self.launcher.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn status_snapshot(&self) -> ExternalTerminalStatus {
        status(self.launcher().as_ref())
    }

    pub async fn refresh(&self) -> ExternalTerminalStatus {
        let found = discover(&self.system).await;
        self.launcher().clone_from(&found);
        status(found.as_ref())
    }

    pub async fn open_project(
        &self,
        project_id: &str,
        request: OpenProjectInTerminalRequest,
    ) -> Result<OpenProjectInTerminalResponse, ServiceError> {
        let (project_id, directory) = project(&self.projects, project_id)?;
        let target = launch_target(directory, request.path.as_deref()).await?;
        if !tokio::fs::metadata(&target).await?.is_dir() {
            return Err(ServiceError::new(
                400,
                "PROJECT_PATH_NOT_DIRECTORY",
                "Terminal launch path must be a directory.",
            ));
        }
        let held = self.launcher().clone();
        let launcher = match held {
            Some(launcher) => Some(launcher),
            None => {
                self.refresh().await;
                self.launcher().clone()
            }
        };
        let Some(launcher) = launcher else {
            return Err(ServiceError::new(
                404,
                "TERMINAL_NOT_AVAILABLE",
                "A supported terminal launcher is not available on this installation.",
            ));
        };
        let dir = target.to_string_lossy().into_owned();
        let mut args: Vec<String> = launcher.args.iter().map(|arg| (*arg).into()).collect();
        if launcher.directory_argument {
            args.push(dir.clone());
        }
        let launch = Launch {
            program: launcher.program,
            args,
            directory: Some(target),
            console: launcher.console,
        };
        (self.system.start)(launch)
            .map_err(|message| ServiceError::new(500, "TERMINAL_OPEN_FAILED", message))?;
        Ok(OpenProjectInTerminalResponse { project_id, dir })
    }
}
