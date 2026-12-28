//! Which shell runs a command and with what environment: the configured or platform bash,
//! and the project's environment manager (direnv, mise, fnm, nvm).

mod config;
mod diagnostics;
mod environment;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::executable::{environment_value, set_environment_value};

pub use config::{ShellConfig, ShellError, ShellLookup, resolve_shell_config, resolve_shell_path};
pub use diagnostics::{format_project_shell_failure, format_spawn_failure};
pub use environment::{Probes, ProjectShellInvocation, resolve_project_shell_invocation};

pub type Environment = HashMap<String, String>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Platform {
    Linux,
    MacOs,
    Windows,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectEnvironmentManager {
    Direnv,
    Mise,
    Fnm,
    Nvm,
}

impl ProjectEnvironmentManager {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direnv => "direnv",
            Self::Mise => "mise",
            Self::Fnm => "fnm",
            Self::Nvm => "nvm",
        }
    }
}

/// What a command is launched with. Shown to the model and part of approval targets.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellLaunchContext {
    pub cwd: String,
    pub executable: String,
    pub shell: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<ProjectEnvironmentManager>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_file: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PrepareShell {
    pub command: String,
    pub cwd: String,
    /// Laid over the server's environment and the non-interactive defaults.
    pub env: Environment,
    pub shell_path: Option<String>,
    /// A login shell (`-lc`): agent background commands, not launches.
    pub login: bool,
    /// `Some(false)` skips the project environment manager.
    pub project_environment: Option<bool>,
}

/// A resolved invocation. It is what a permission check saw, so starting it looks
/// nothing up again.
#[derive(Clone, Debug)]
pub struct PreparedShell {
    command: String,
    cwd: String,
    invocation: ProjectShellInvocation,
}

impl PreparedShell {
    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn cwd(&self) -> &str {
        &self.cwd
    }

    pub fn launch(&self) -> &ShellLaunchContext {
        &self.invocation.launch
    }

    pub fn program(&self) -> &str {
        &self.invocation.shell
    }

    pub fn args(&self) -> &[String] {
        &self.invocation.args
    }

    pub fn env(&self) -> &Environment {
        &self.invocation.env
    }

    /// The process to start. A failure to start it is reported with
    /// [`format_spawn_failure`], never with the argument list.
    pub fn spawn_spec(
        &self,
        policy: crate::process::RequestedPolicy,
        detach_output_after_exit: bool,
    ) -> crate::process::SpawnSpec {
        crate::process::SpawnSpec {
            command: self.invocation.shell.clone(),
            args: self.invocation.args.clone(),
            cwd: Some(self.cwd.clone()),
            env: Some(self.invocation.env.clone()),
            policy,
            detach_output_after_exit,
        }
    }
}

/// The server's own environment; values that are not Unicode are replaced.
pub fn process_environment() -> Environment {
    std::env::vars_os()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

/// Resolves shell, project environment manager and environment. Probes the file system
/// and may run `which`/`where`, so call it from a blocking thread.
pub fn prepare_shell(request: PrepareShell) -> Result<PreparedShell, ShellError> {
    prepare_shell_with(
        request,
        process_environment(),
        &ShellLookup::system(),
        &Probes::system(),
    )
}

fn prepare_shell_with(
    request: PrepareShell,
    base: Environment,
    lookup: &ShellLookup<'_>,
    probes: &Probes<'_>,
) -> Result<PreparedShell, ShellError> {
    let windows = lookup.platform == Platform::Windows;
    let mut search = base.clone();
    for (key, value) in &request.env {
        set_environment_value(&mut search, key, value, windows);
    }
    let mut shell = resolve_shell_config(request.shell_path.as_deref(), &search, lookup)?;
    if request.login {
        shell.args = vec!["-lc".to_string()];
    }
    let mut env = base;
    for (key, value) in [
        ("PAGER", "cat"),
        ("GIT_PAGER", "cat"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("TERM", "dumb"),
    ] {
        set_environment_value(&mut env, key, value, windows);
    }
    if windows {
        // An MSYS2 or Git Bash login shell otherwise starts in `$HOME`, and Python
        // would read and write files in the ANSI code page.
        for key in ["CHERE_INVOKING", "PYTHONUTF8"] {
            if environment_value(&env, key).is_none() {
                env.insert(key.to_string(), "1".to_string());
            }
        }
    }
    for (key, value) in &request.env {
        set_environment_value(&mut env, key, value, windows);
    }
    let invocation = resolve_project_shell_invocation(
        &request.command,
        &request.cwd,
        env,
        &shell,
        request.project_environment != Some(false),
        probes,
    );
    Ok(PreparedShell {
        command: request.command,
        cwd: request.cwd,
        invocation,
    })
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
