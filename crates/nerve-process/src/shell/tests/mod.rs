use std::collections::HashSet;

use super::*;

const ROOT: &str = if cfg!(windows) {
    "C:\\fixture"
} else {
    "/fixture"
};

fn p(parts: &[&str]) -> String {
    let mut path = std::path::PathBuf::from(ROOT);
    path.extend(parts);
    path.to_string_lossy().into_owned()
}

fn workspace(name: &str) -> String {
    p(&["workspace", "project", name])
}

fn app() -> String {
    p(&["workspace", "project", "packages", "app"])
}

fn tool(name: &str) -> String {
    p(&["tools", name])
}

fn shell() -> ShellConfig {
    ShellConfig {
        shell: p(&["bin", "bash"]),
        args: vec!["-c".to_string()],
    }
}

fn env(pairs: &[(&str, String)]) -> Environment {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), value.clone()))
        .collect()
}

fn resolve(
    files: &[String],
    environment: Environment,
    platform: Platform,
    executables: &[String],
) -> ProjectShellInvocation {
    let files: HashSet<String> = files.iter().cloned().collect();
    let executables: HashSet<String> = executables.iter().cloned().collect();
    let probes = Probes {
        platform,
        path_exists: Box::new(move |path| files.contains(path)),
        path_is_executable: Box::new(move |path| executables.contains(path)),
    };
    resolve_project_shell_invocation(
        "node --version",
        &app(),
        environment,
        &shell(),
        true,
        &probes,
    )
}

fn linux(
    files: &[String],
    environment: Environment,
    executables: &[String],
) -> ProjectShellInvocation {
    resolve(files, environment, Platform::Linux, executables)
}

fn path() -> Environment {
    env(&[("PATH", p(&["tools"]))])
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_string()).collect()
}

#[test]
fn keeps_the_base_invocation_without_a_manager() {
    let result = linux(&[], path(), &[]);
    assert_eq!(result.shell, shell().shell);
    assert_eq!(result.args, strings(&["-c", "node --version"]));
    assert_eq!(result.env, path());
    assert_eq!(
        serde_json::to_value(&result.launch).unwrap(),
        serde_json::json!({ "cwd": app(), "executable": shell().shell, "shell": shell().shell })
    );
}

#[test]
fn direnv_wins() {
    let result = linux(
        &[
            workspace(".envrc"),
            workspace("mise.toml"),
            workspace(".nvmrc"),
        ],
        path(),
        &[tool("direnv"), tool("mise"), tool("fnm")],
    );
    assert_eq!(
        result.launch.manager,
        Some(ProjectEnvironmentManager::Direnv)
    );
    assert_eq!(result.launch.config_file, Some(workspace(".envrc")));
    assert_eq!(result.shell, tool("direnv"));
    assert_eq!(
        result.args,
        strings(&["exec", &app(), &shell().shell, "-c", "node --version"])
    );
}

#[test]
fn mise_runs_paranoid_without_installing() {
    let mut environment = path();
    environment.insert("MISE_PARANOID".into(), "0".into());
    let result = linux(&[workspace(".mise.toml")], environment, &[tool("mise")]);
    assert_eq!(result.launch.manager, Some(ProjectEnvironmentManager::Mise));
    assert_eq!(
        result.args,
        strings(&["exec", "--", &shell().shell, "-c", "node --version"])
    );
    assert_eq!(result.env["MISE_PARANOID"], "1");
    assert_eq!(result.env["MISE_AUTO_INSTALL"], "false");
    assert_eq!(result.env["MISE_EXEC_AUTO_INSTALL"], "false");
}

#[test]
fn tool_versions_needs_an_active_mise() {
    let files = [workspace(".tool-versions")];
    let executables = [tool("mise")];
    assert_eq!(linux(&files, path(), &executables).launch.manager, None);
    let mut environment = path();
    environment.insert("MISE_SHELL".into(), "bash".into());
    let result = linux(&files, environment, &executables);
    assert_eq!(result.launch.manager, Some(ProjectEnvironmentManager::Mise));
    assert_eq!(result.launch.config_file, Some(workspace(".tool-versions")));
}

#[test]
fn fnm_gets_the_nearest_version_file() {
    let version = p(&["workspace", "project", "packages", "app", ".node-version"]);
    let result = linux(
        &[workspace(".nvmrc"), version.clone()],
        path(),
        &[tool("fnm")],
    );
    assert_eq!(result.launch.manager, Some(ProjectEnvironmentManager::Fnm));
    assert_eq!(
        result.args,
        strings(&[
            "exec",
            &format!("--using={version}"),
            "--log-level=error",
            "--",
            &shell().shell,
            "-c",
            "node --version",
        ])
    );
}

#[test]
fn nvm_is_sourced_without_paths_in_shell_syntax() {
    let nvm = p(&["home", "user's files", ".nvm"]);
    let script = p(&["home", "user's files", ".nvm", "nvm.sh"]);
    let result = linux(
        &[workspace(".nvmrc"), script],
        env(&[("NVM_DIR", nvm.clone())]),
        &[],
    );
    assert_eq!(result.launch.manager, Some(ProjectEnvironmentManager::Nvm));
    assert_eq!(result.shell, shell().shell);
    assert_eq!(result.env["NVM_DIR"], nvm);
    assert_eq!(
        result.args,
        strings(&[
            "-c",
            ". \"$NVM_DIR/nvm.sh\" && nvm use --silent &&\nnode --version"
        ])
    );
}

#[test]
fn the_active_node_manager_is_preferred() {
    let nvm = p(&["custom", "nvm"]);
    let files = [workspace(".nvmrc"), p(&["custom", "nvm", "nvm.sh"])];
    let executables = [tool("fnm")];
    let mut environment = path();
    environment.insert("NVM_DIR".into(), nvm);
    assert_eq!(
        linux(&files, environment.clone(), &executables)
            .launch
            .manager,
        Some(ProjectEnvironmentManager::Nvm)
    );
    environment.insert("FNM_MULTISHELL_PATH".into(), p(&["tmp", "fnm"]));
    assert_eq!(
        linux(&files, environment, &executables).launch.manager,
        Some(ProjectEnvironmentManager::Fnm)
    );
}

#[test]
fn nvm_is_found_through_xdg_first_and_never_on_windows() {
    let files = [
        workspace(".nvmrc"),
        p(&["xdg", "nvm", "nvm.sh"]),
        p(&["home", ".nvm", "nvm.sh"]),
    ];
    let environment = env(&[("HOME", p(&["home"])), ("XDG_CONFIG_HOME", p(&["xdg"]))]);
    assert_eq!(
        linux(&files, environment.clone(), &[]).env["NVM_DIR"],
        p(&["xdg", "nvm"])
    );
    assert_eq!(
        resolve(&files, environment, Platform::Windows, &[])
            .launch
            .manager,
        None
    );
}

#[test]
fn a_disabled_project_environment_probes_nothing() {
    let probes = Probes {
        platform: Platform::Linux,
        path_exists: Box::new(|_| panic!("probed")),
        path_is_executable: Box::new(|_| panic!("probed")),
    };
    let result = resolve_project_shell_invocation("x", &app(), path(), &shell(), false, &probes);
    assert_eq!(result.args, strings(&["-c", "x"]));
    assert_eq!(result.env, path());
}

#[test]
fn windows_reads_path_and_pathext_in_any_case() {
    let executable = tool("fnm.EXE");
    let result = resolve(
        &[p(&["workspace", "project", "packages", "app", ".nvmrc"])],
        env(&[
            ("Path", p(&["tools"])),
            ("PATHEXT", ".COM;.EXE".to_string()),
        ]),
        Platform::Windows,
        std::slice::from_ref(&executable),
    );
    assert_eq!(result.shell, executable);
}

fn lookup<'a>(
    platform: Platform,
    files: &'a [&'a str],
    run: impl Fn(&str, &[&str]) -> Option<(i32, String)> + 'a,
) -> ShellLookup<'a> {
    ShellLookup {
        platform,
        path_exists: Box::new(move |path| files.contains(&path)),
        run_command: Box::new(run),
    }
}

fn config(
    platform: Platform,
    files: &[&str],
    environment: &[(&str, &str)],
    custom: Option<&str>,
    run: impl Fn(&str, &[&str]) -> Option<(i32, String)>,
) -> Result<String, ShellError> {
    let environment = environment
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect();
    resolve_shell_config(custom, &environment, &lookup(platform, files, run))
        .map(|config| config.shell)
}

fn nothing(_: &str, _: &[&str]) -> Option<(i32, String)> {
    Some((1, String::new()))
}

#[test]
fn a_custom_shell_must_exist() {
    let custom = "C:\\tools\\bash.exe";
    assert_eq!(
        config(Platform::Windows, &[custom], &[], Some(custom), nothing),
        Ok(custom.to_string())
    );
    assert_eq!(
        config(Platform::Linux, &[], &[], Some(" /x/bash "), nothing)
            .unwrap_err()
            .0,
        "Custom shell path not found: /x/bash"
    );
}

#[test]
fn windows_finds_git_bash() {
    let system = "C:\\Program Files\\Git\\bin\\bash.exe";
    assert_eq!(
        config(
            Platform::Windows,
            &[system],
            &[("ProgramFiles", "C:\\Program Files")],
            None,
            nothing
        ),
        Ok(system.to_string())
    );
    let user = "C:\\Users\\dev\\AppData\\Local\\Programs\\Git\\bin\\bash.exe";
    assert_eq!(
        config(
            Platform::Windows,
            &[user],
            &[("LOCALAPPDATA", "C:\\Users\\dev\\AppData\\Local")],
            None,
            nothing
        ),
        Ok(user.to_string())
    );
}

#[test]
fn windows_reads_its_folders_in_any_case() {
    let system = "C:\\Program Files\\Git\\bin\\bash.exe";
    assert_eq!(
        config(
            Platform::Windows,
            &[system],
            &[("PROGRAMFILES", "C:\\Program Files")],
            None,
            nothing
        ),
        Ok(system.to_string())
    );
}

#[test]
fn windows_skips_the_wsl_launcher() {
    let wsl = "C:\\Windows\\System32\\bash.exe";
    let msys = "D:\\msys64\\usr\\bin\\bash.exe";
    let run = move |command: &str, args: &[&str]| {
        (command == "where" && args == ["bash.exe"]).then(|| (0, format!("{wsl}\r\n{msys}\r\n")))
    };
    assert_eq!(
        config(
            Platform::Windows,
            &[wsl, msys],
            &[("SystemRoot", "c:\\windows")],
            None,
            run
        ),
        Ok(msys.to_string())
    );
}

#[test]
fn windows_derives_bash_from_git() {
    for directory in ["cmd", "bin"] {
        for bash in ["bin", "usr\\bin"] {
            let git = format!("D:\\Portable Git\\{directory}\\git.exe");
            let shell = format!("D:\\Portable Git\\{bash}\\bash.exe");
            let files = [git.as_str(), shell.as_str()];
            let found = git.clone();
            let run = move |_: &str, args: &[&str]| {
                (args == ["git.exe"]).then(|| (0, format!("{found}\r\n")))
            };
            assert_eq!(
                config(Platform::Windows, &files, &[], None, run),
                Ok(shell.clone())
            );
        }
    }
}

#[test]
fn windows_without_bash_lists_what_was_searched() {
    let error = config(
        Platform::Windows,
        &[],
        &[("ProgramFiles", "C:\\Program Files")],
        None,
        nothing,
    )
    .unwrap_err();
    assert!(
        error
            .0
            .starts_with("No bash shell found. Options:\n  1. Install Git for Windows")
    );
    assert!(
        error
            .0
            .ends_with("\n  C:\\Program Files\\Git\\bin\\bash.exe")
    );
}

#[test]
fn unix_order() {
    let found = |_: &str, _: &[&str]| Some((0, "/usr/local/bin/bash\n".to_string()));
    assert_eq!(
        config(Platform::Linux, &["/bin/bash"], &[], None, nothing),
        Ok("/bin/bash".to_string())
    );
    assert_eq!(
        config(Platform::Linux, &[], &[], None, found),
        Ok("/usr/local/bin/bash".to_string())
    );
    assert_eq!(
        config(Platform::Linux, &[], &[], None, nothing),
        Ok("sh".to_string())
    );
    let brew = |_: &str, _: &[&str]| Some((0, "/bin/bash\n/opt/homebrew/bin/bash\n".to_string()));
    assert_eq!(
        config(
            Platform::MacOs,
            &["/bin/bash", "/opt/homebrew/bin/bash"],
            &[],
            None,
            brew
        ),
        Ok("/opt/homebrew/bin/bash".to_string())
    );
}

#[test]
fn prepare_layers_the_environment_and_marks_login() {
    let prepared = prepare_shell_with(
        PrepareShell {
            command: "echo".into(),
            cwd: app(),
            env: env(&[("TERM", "xterm".into())]),
            login: true,
            project_environment: Some(false),
            ..Default::default()
        },
        env(&[("PAGER", "less".into()), ("KEEP", "1".into())]),
        &lookup(Platform::Linux, &["/bin/bash"], nothing),
        &Probes {
            platform: Platform::Linux,
            ..Probes::system()
        },
    )
    .unwrap();
    assert_eq!(prepared.program(), "/bin/bash");
    assert_eq!(prepared.args(), strings(&["-lc", "echo"]));
    assert_eq!(prepared.env()["PAGER"], "cat");
    assert_eq!(prepared.env()["TERM"], "xterm");
    assert_eq!(prepared.env()["KEEP"], "1");
    assert_eq!(prepared.env()["GIT_TERMINAL_PROMPT"], "0");
}

fn launch() -> ShellLaunchContext {
    ShellLaunchContext {
        cwd: "/workspace/app".into(),
        executable: "/tools/fnm".into(),
        shell: "/bin/bash".into(),
        manager: Some(ProjectEnvironmentManager::Fnm),
        config_file: Some("/workspace/.nvmrc".into()),
    }
}

#[test]
fn failure_block_is_exact() {
    assert_eq!(
        format_project_shell_failure(&launch()),
        "\n[Nerve project-environment diagnostic]\ncwd: \"/workspace/app\"\nexecutable: \"/tools/fnm\"\nshell: \"/bin/bash\"\nmanager: \"fnm\"\nconfig: \"/workspace/.nvmrc\"\nProject activation or the submitted command may have failed. This diagnostic does not establish which stage failed.\nFor commands that intentionally skip Nerve-managed project activation, set projectEnvironment: false; the inherited environment and shell startup files still apply.\n[/Nerve project-environment diagnostic]\n"
    );
}

#[test]
fn fields_are_escaped_and_bounded() {
    let hostile = ShellLaunchContext {
        cwd: "dir\nforged\r\t\0\u{1b}\u{85}\u{2028}\u{202e}\u{2066}\"\\end".into(),
        executable: "a".repeat(10_000),
        ..launch()
    };
    let text = format_project_shell_failure(&hostile);
    assert!(text.contains(
        "cwd: \"dir\\nforged\\r\\t\\u0000\\u001b\\u0085\\u2028\\u202e\\u2066\\\"\\\\end\""
    ));
    let executable = text
        .lines()
        .find(|line| line.starts_with("executable:"))
        .unwrap();
    assert!(executable.ends_with("…\""));
    assert!(executable.len() < 260);
}

#[test]
fn spawn_failure_names_no_arguments() {
    assert_eq!(
        format_spawn_failure(
            &ShellLaunchContext {
                manager: None,
                config_file: None,
                ..launch()
            },
            Some("ENOENT"),
            None,
            Some(false)
        ),
        "Shell process spawn failed (not a normal command exit).\ncwd: \"/workspace/app\"\nexecutable: \"/tools/fnm\"\nshell: \"/bin/bash\"\ncode: \"ENOENT\"\nretryable: false\nCheck that the executable and cwd exist and are accessible."
    );
}

#[test]
fn a_macos_login_shell_gets_the_leading_path_back() {
    let shell = ShellConfig {
        shell: p(&["bin", "bash"]),
        args: vec!["-lc".to_string()],
    };
    let resolve = |platform| {
        resolve_project_shell_invocation(
            "node -v",
            &app(),
            Environment::new(),
            &shell,
            false,
            &Probes {
                platform,
                path_exists: Box::new(|_| false),
                path_is_executable: Box::new(|_| false),
            },
        )
        .args
    };
    assert_eq!(resolve(Platform::Linux), strings(&["-lc", "node -v"]));
    let args = resolve(Platform::MacOs);
    assert_eq!(args[0], "-c");
    assert_eq!(args[2], shell.shell);
    assert!(args[3].ends_with("\nnode -v"), "{}", args[3]);
}

/// The script itself, with a login profile that moves the system folders to the front as
/// `path_helper` does.
#[cfg(unix)]
#[test]
fn the_leading_path_survives_a_reordering_profile() {
    let home = std::env::temp_dir().join(format!("nerve-login-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join(".bash_profile"),
        "PATH=/usr/bin:/bin:$PATH:/from-profile\n",
    )
    .unwrap();
    let shell = ShellConfig {
        shell: "/bin/bash".to_string(),
        args: vec!["-lc".to_string()],
    };
    let invocation = resolve_project_shell_invocation(
        "printf '%s|%s' \"$PATH\" \"$0\"",
        "/",
        Environment::new(),
        &shell,
        false,
        &Probes {
            platform: Platform::MacOs,
            path_exists: Box::new(|_| false),
            path_is_executable: Box::new(|_| false),
        },
    );
    let output = std::process::Command::new(&invocation.shell)
        .args(&invocation.args)
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/venv/bin:/a b:/usr/bin:/later")
        .output()
        .unwrap();
    std::fs::remove_dir_all(&home).unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let (path, name) = text.split_once('|').unwrap();
    assert!(path.starts_with("/venv/bin:/a b:"), "{path}");
    assert!(path.ends_with(":/from-profile"), "{path}");
    assert_eq!(name, "/bin/bash");
}

#[test]
fn windows_shells_keep_their_directory_and_take_overrides_in_any_case() {
    let request = PrepareShell {
        command: "echo".to_string(),
        cwd: app(),
        env: env(&[("PATH", "mine".to_string())]),
        ..PrepareShell::default()
    };
    let lookup = ShellLookup {
        platform: Platform::Windows,
        path_exists: Box::new(|_| true),
        run_command: Box::new(nothing),
    };
    let prepared = prepare_shell_with(
        request,
        env(&[
            ("Path", "theirs".to_string()),
            ("ProgramFiles", "C:\\Program Files".to_string()),
        ]),
        &lookup,
        &Probes {
            platform: Platform::Windows,
            path_exists: Box::new(|_| false),
            path_is_executable: Box::new(|_| false),
        },
    )
    .unwrap();
    assert_eq!(prepared.env().get("PATH").unwrap(), "mine");
    assert!(!prepared.env().contains_key("Path"));
    assert_eq!(prepared.env().get("CHERE_INVOKING").unwrap(), "1");
    assert_eq!(prepared.env().get("PYTHONUTF8").unwrap(), "1");
}

#[test]
fn windows_skips_the_store_wsl_alias() {
    let alias = "C:\\Users\\me\\AppData\\Local\\Microsoft\\WindowsApps\\bash.exe";
    let real = "D:\\tools\\bash.exe";
    let lookup = ShellLookup {
        platform: Platform::Windows,
        path_exists: Box::new(move |path| path == alias || path == real),
        run_command: Box::new(move |_, _| Some((0, format!("{alias}\r\n{real}\r\n")))),
    };
    let config = resolve_shell_config(None, &Environment::new(), &lookup).unwrap();
    assert_eq!(config.shell, real);
}
