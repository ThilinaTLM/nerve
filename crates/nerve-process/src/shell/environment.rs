use std::path::{Component, Path, PathBuf};

use super::{Environment, Platform, ProjectEnvironmentManager, ShellConfig, ShellLaunchContext};

/// How the machine is inspected; tests replace it.
pub struct Probes<'a> {
    pub platform: Platform,
    pub path_exists: Box<dyn Fn(&str) -> bool + 'a>,
    pub path_is_executable: Box<dyn Fn(&str) -> bool + 'a>,
}

impl Probes<'_> {
    pub fn system() -> Self {
        Self {
            platform: Platform::current(),
            path_exists: Box::new(|path| Path::new(path).exists()),
            path_is_executable: Box::new(is_executable),
        }
    }
}

#[cfg(unix)]
fn is_executable(path: &str) -> bool {
    let Ok(path) = std::ffi::CString::new(path) else {
        return false;
    };
    // SAFETY: `path` is a valid NUL-terminated string for the duration of the call.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

#[cfg(not(unix))]
fn is_executable(path: &str) -> bool {
    Path::new(path).exists()
}

#[derive(Clone, Debug)]
pub struct ProjectShellInvocation {
    pub shell: String,
    pub args: Vec<String>,
    pub env: Environment,
    pub launch: ShellLaunchContext,
}

const MISE_CONFIG_FILES: [&str; 5] = [
    "mise.toml",
    ".mise.toml",
    "mise.local.toml",
    ".mise.local.toml",
    "mise/config.toml",
];

/// Keeps the `PATH` entries ahead of the system folders, then starts the login shell.
const KEEP_LEADING_PATH: &str = r#"lead=; rest=$PATH:
while [ -n "$rest" ]; do
  dir=${rest%%:*}; rest=${rest#*:}
  case $dir in /usr/bin|/bin|/usr/sbin|/sbin) break ;; esac
  lead=$lead${dir:+$dir:}
done
export NERVE_LEADING_PATH="$lead"
exec "$0" -lc "$1""#;

const RESTORE_LEADING_PATH: &str = r#"PATH="$NERVE_LEADING_PATH$PATH"; unset NERVE_LEADING_PATH"#;

/// The arguments that make `shell` run `command`.
///
/// A macOS login shell runs `path_helper`, which moves the system folders in front of
/// everything inherited, so a version manager's or virtual environment's programs would
/// lose to the system's. There the login shell gets those folders put back in front; it
/// still has every folder its profile adds.
fn shell_arguments(shell: &ShellConfig, command: String, platform: Platform) -> Vec<String> {
    if platform == Platform::MacOs && shell.args == ["-lc"] {
        return vec![
            "-c".to_string(),
            KEEP_LEADING_PATH.to_string(),
            shell.shell.clone(),
            format!("{RESTORE_LEADING_PATH}\n{command}"),
        ];
    }
    let mut args = shell.args.clone();
    args.push(command);
    args
}

/// `path.join`: the parts joined and `.`/`..` resolved without touching the disk.
fn join(base: &str, relative: &str) -> String {
    let mut out = PathBuf::new();
    for component in Path::new(base).join(relative).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out.to_string_lossy().into_owned()
}

fn parent(path: &str) -> Option<String> {
    Path::new(path)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| parent.to_string_lossy().into_owned())
}

struct Resolution<'a, 'b> {
    command: &'a str,
    cwd: &'a str,
    env: &'a Environment,
    shell: &'a ShellConfig,
    probes: &'a Probes<'b>,
}

impl Resolution<'_, '_> {
    /// A variable that is set and not empty.
    fn value(&self, name: &str) -> Option<&str> {
        self.env
            .get(name)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    /// Windows spells `Path` and `PATHEXT` in any case.
    fn value_ignoring_case(&self, name: &str) -> Option<&str> {
        match self.env.get(name) {
            Some(value) => Some(value.as_str()),
            None => self
                .env
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.as_str()),
        }
    }

    fn exists(&self, path: &str) -> bool {
        (self.probes.path_exists)(path)
    }

    /// The first of `relative` found in the working directory or an ancestor.
    fn ancestor_file(&self, relative: &[&str]) -> Option<String> {
        let mut directory = self.cwd.to_string();
        loop {
            for path in relative {
                let candidate = join(&directory, path);
                if self.exists(&candidate) {
                    return Some(candidate);
                }
            }
            match parent(&directory) {
                Some(up) if up != directory => directory = up,
                _ => return None,
            }
        }
    }

    fn executable(&self, name: &str) -> Option<String> {
        let path = self
            .value_ignoring_case("PATH")
            .filter(|path| !path.is_empty())?;
        let windows = self.probes.platform == Platform::Windows;
        let mut extensions: Vec<String> = Vec::new();
        if windows {
            let configured: Vec<&str> = match self.value_ignoring_case("PATHEXT") {
                Some(value) => value.split(';').filter(|part| !part.is_empty()).collect(),
                None => vec![".COM", ".EXE", ".BAT", ".CMD"],
            };
            for extension in configured {
                for candidate in [extension.to_string(), extension.to_lowercase()] {
                    if !extensions.contains(&candidate) {
                        extensions.push(candidate);
                    }
                }
            }
        } else {
            extensions.push(String::new());
        }
        let separator = if windows || cfg!(windows) { ';' } else { ':' };
        for directory in path.split(separator).filter(|part| !part.is_empty()) {
            let directory = if Path::new(directory).is_absolute() {
                directory.to_string()
            } else {
                join(self.cwd, directory)
            };
            for extension in &extensions {
                let candidate = join(&directory, &format!("{name}{extension}"));
                if (self.probes.path_is_executable)(&candidate) {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn wrapped(
        &self,
        manager: ProjectEnvironmentManager,
        executable: String,
        args: Vec<String>,
        config_file: String,
        env: Environment,
    ) -> ProjectShellInvocation {
        ProjectShellInvocation {
            shell: executable.clone(),
            args,
            env,
            launch: ShellLaunchContext {
                cwd: self.cwd.to_string(),
                executable,
                shell: self.shell.shell.clone(),
                manager: Some(manager),
                config_file: Some(config_file),
            },
        }
    }

    /// `prefix`, then the shell running the command.
    fn through(&self, prefix: &[&str]) -> Vec<String> {
        let mut args: Vec<String> = prefix.iter().map(|part| (*part).to_string()).collect();
        args.push(self.shell.shell.clone());
        args.extend(shell_arguments(
            self.shell,
            self.command.to_string(),
            self.probes.platform,
        ));
        args
    }

    fn direnv(&self) -> Option<ProjectShellInvocation> {
        let config = self.ancestor_file(&[".envrc"])?;
        let executable = self.executable("direnv")?;
        let args = self.through(&["exec", self.cwd]);
        Some(self.wrapped(
            ProjectEnvironmentManager::Direnv,
            executable,
            args,
            config,
            self.env.clone(),
        ))
    }

    fn mise(&self) -> Option<ProjectShellInvocation> {
        let config = self.ancestor_file(&MISE_CONFIG_FILES).or_else(|| {
            self.value("MISE_SHELL")?;
            self.ancestor_file(&[".tool-versions"])
        })?;
        let executable = self.executable("mise")?;
        let mut env = self.env.clone();
        for (key, value) in [
            ("MISE_AUTO_INSTALL", "false"),
            ("MISE_EXEC_AUTO_INSTALL", "false"),
            ("MISE_PARANOID", "1"),
        ] {
            env.insert(key.to_string(), value.to_string());
        }
        let args = self.through(&["exec", "--"]);
        Some(self.wrapped(
            ProjectEnvironmentManager::Mise,
            executable,
            args,
            config,
            env,
        ))
    }

    fn nvm_script(&self) -> Option<String> {
        if self.probes.platform == Platform::Windows {
            return None;
        }
        [
            self.value("NVM_DIR").map(str::to_string),
            self.value("XDG_CONFIG_HOME").map(|root| join(root, "nvm")),
            self.value("HOME").map(|home| join(home, ".nvm")),
        ]
        .into_iter()
        .flatten()
        .map(|directory| join(&directory, "nvm.sh"))
        .find(|script| self.exists(script))
    }

    fn node_manager(&self) -> Option<ProjectShellInvocation> {
        let version_file = self.ancestor_file(&[".node-version", ".nvmrc"])?;
        let fnm = self.executable("fnm");
        let nvm = version_file
            .ends_with(".nvmrc")
            .then(|| self.nvm_script())
            .flatten();
        let use_fnm = |executable: String| {
            let using = format!("--using={version_file}");
            let args = self.through(&["exec", &using, "--log-level=error", "--"]);
            self.wrapped(
                ProjectEnvironmentManager::Fnm,
                executable,
                args,
                version_file.clone(),
                self.env.clone(),
            )
        };
        let use_nvm = |script: String| {
            let mut env = self.env.clone();
            env.insert("NVM_DIR".to_string(), parent(&script).unwrap_or_default());
            let script = format!(
                ". \"$NVM_DIR/nvm.sh\" && nvm use --silent &&\n{}",
                self.command
            );
            let args = shell_arguments(self.shell, script, self.probes.platform);
            self.wrapped(
                ProjectEnvironmentManager::Nvm,
                self.shell.shell.clone(),
                args,
                version_file.clone(),
                env,
            )
        };
        let fnm_active =
            self.value("FNM_MULTISHELL_PATH").is_some() || self.value("FNM_DIR").is_some();
        match (fnm, nvm) {
            (Some(fnm), _) if fnm_active => Some(use_fnm(fnm)),
            (_, Some(nvm)) if self.value("NVM_DIR").is_some() => Some(use_nvm(nvm)),
            (Some(fnm), _) => Some(use_fnm(fnm)),
            (None, Some(nvm)) => Some(use_nvm(nvm)),
            (None, None) => None,
        }
    }
}

/// Wraps the command in the project's environment manager, when the project declares one
/// and its binary is installed. Nothing is installed or approved implicitly.
pub fn resolve_project_shell_invocation(
    command: &str,
    cwd: &str,
    env: Environment,
    shell: &ShellConfig,
    project_environment: bool,
    probes: &Probes<'_>,
) -> ProjectShellInvocation {
    if project_environment {
        let resolution = Resolution {
            command,
            cwd,
            env: &env,
            shell,
            probes,
        };
        if let Some(invocation) = resolution
            .direnv()
            .or_else(|| resolution.mise())
            .or_else(|| resolution.node_manager())
        {
            return invocation;
        }
    }
    let args = shell_arguments(shell, command.to_string(), probes.platform);
    ProjectShellInvocation {
        shell: shell.shell.clone(),
        args,
        env,
        launch: ShellLaunchContext {
            cwd: cwd.to_string(),
            executable: shell.shell.clone(),
            shell: shell.shell.clone(),
            manager: None,
            config_file: None,
        },
    }
}
