//! One server process on a slot home, in an environment built from nothing.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::process::{Child, Command};

/// What a run owns: the home path and ports of one slot.
pub struct Slot {
    pub number: u32,
    pub home: PathBuf,
    pub http: u16,
    pub https: u16,
    _lock: std::fs::File,
}

/// 81 and 82 stay free for servers started by hand.
const SLOTS: [u32; 20] = [
    72, 80, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100,
];

impl Slot {
    /// Claims a free slot with a machine-wide file lock, so that runs of other
    /// agents and checkouts keep out.
    pub fn claim(checkout: &Path) -> Result<Self, String> {
        let locks = std::env::temp_dir().join("nerve-scenario");
        std::fs::create_dir_all(&locks).map_err(|e| e.to_string())?;
        for number in SLOTS {
            let lock = std::fs::File::create(locks.join(format!("slot-{number}.lock")))
                .map_err(|e| e.to_string())?;
            if lock.try_lock().is_err() {
                continue;
            }
            // The slot rule of `crate::slot`.
            let http = 43967 + 2 * (number as u16 - 1);
            let https = http + 1;
            if [http, https]
                .iter()
                .any(|port| TcpListener::bind(("127.0.0.1", *port)).is_err())
            {
                continue;
            }
            let home = crate::slot::slots(checkout).join(format!("{number}/home"));
            if std::fs::symlink_metadata(&home).is_ok_and(|meta| !meta.is_dir()) {
                return Err(format!("{} is not a directory", home.display()));
            }
            return Ok(Self {
                number,
                home,
                http,
                https,
                _lock: lock,
            });
        }
        Err("every scenario slot (72, 80, 83 to 100) is in use".to_owned())
    }
}

/// The server to test.
#[derive(Clone, Debug)]
pub struct Implementation {
    /// The `nerve-server` binary.
    pub program: PathBuf,
    pub assets: Option<PathBuf>,
}

pub struct Surroundings<'a> {
    pub slot: &'a Slot,
    pub user_home: &'a Path,
    pub bin: &'a Path,
    pub logs: &'a Path,
    pub proxy: &'a str,
    pub run_id: &'a str,
}

pub struct Server {
    child: Child,
    pub log: PathBuf,
}

/// The folders of the system's own programs, and of Git on Windows.
fn system_folders() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return ["/usr/bin", "/bin"].map(PathBuf::from).to_vec();
    }
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).unwrap_or_default());
    let system = folder("SystemRoot").join("System32");
    vec![
        folder("ProgramFiles").join("Git").join("cmd"),
        system.join("WindowsPowerShell").join("v1.0"),
        system,
    ]
}

fn node() -> Result<PathBuf, String> {
    std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .map(|directory| directory.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|path| path.is_file())
        .ok_or("node is not on PATH".to_owned())
}

impl Server {
    pub fn start(implementation: &Implementation, around: &Surroundings) -> Result<Self, String> {
        let program = &implementation.program;
        let node = node()?;
        let mut command = Command::new(program);
        // Only the system's programs and `node`: the folder node is installed
        // in often holds other tools, which the servers would discover.
        #[cfg(unix)]
        if !around.bin.join("node").exists() {
            std::os::unix::fs::symlink(&node, around.bin.join("node"))
                .map_err(|e| format!("cannot link node: {e}"))?;
        }
        // Tools a server looks for and builds on when installed: answer as if
        // they were not, so every machine sees the same skills.
        #[cfg(unix)]
        if !around.bin.join("agent-browser").exists() {
            std::os::unix::fs::symlink("/usr/bin/false", around.bin.join("agent-browser"))
                .map_err(|e| format!("cannot stub agent-browser: {e}"))?;
        }
        let path =
            std::env::join_paths(std::iter::once(around.bin.to_path_buf()).chain(system_folders()))
                .map_err(|e| e.to_string())?;
        let home = around.user_home;
        command
            .env_clear()
            .env("PATH", path)
            .env("NERVE_HOME", &around.slot.home)
            .env("NERVE_HOST", "127.0.0.1")
            .env("NERVE_PORT", around.slot.http.to_string())
            .env("NERVE_HTTPS_PORT", around.slot.https.to_string())
            .env("NERVE_ALLOW_REMOTE", "0")
            .env("NERVE_MOBILE_HTTPS", "0")
            .env("NERVE_NODE", &node)
            .env("NERVE_OAUTH_REFRESH", "off")
            .env("NERVE_SHUTDOWN_ON_STDIN_CLOSE", "1")
            .env("NERVE_SCENARIO_RUN", around.run_id)
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env("TZ", "UTC")
            .env("LANG", "C.UTF-8")
            .env("SHELL", "/bin/bash")
            .env("HTTP_PROXY", around.proxy)
            .env("HTTPS_PROXY", around.proxy)
            .env("NO_PROXY", "127.0.0.1,localhost");
        #[cfg(windows)]
        {
            // What Windows programs, Git Bash and PowerShell cannot do without.
            for name in [
                "SystemRoot",
                "SystemDrive",
                "ComSpec",
                "PATHEXT",
                "ProgramFiles",
                "ProgramData",
                "TEMP",
                "TMP",
            ] {
                if let Some(value) = std::env::var_os(name) {
                    command.env(name, value);
                }
            }
            command
                .env_remove("SHELL")
                .env("USERPROFILE", home)
                .env("APPDATA", home.join("AppData/Roaming"))
                .env("LOCALAPPDATA", home.join("AppData/Local"));
        }
        if let Some(assets) = &implementation.assets {
            command.env("NERVE_ASSETS_DIR", assets);
        }
        let log = |stream: &str| around.logs.join(format!("{stream}.log"));
        let open = |path: PathBuf| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|e| e.to_string())
        };
        command
            .current_dir(home)
            .stdin(Stdio::piped())
            .stdout(open(log("server"))?)
            .stderr(open(log("server"))?)
            .kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        let child = command
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
        Ok(Self {
            child,
            log: log("server"),
        })
    }

    /// Waits until `/api/health` answers that the server is ready.
    pub async fn ready(&mut self, slot: &Slot) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(90);
        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("HTTP client");
        let url = format!("http://127.0.0.1:{}/api/health", slot.http);
        let mut last = String::from("no answer");
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(format!(
                    "the server exited with {status} before it was ready:\n{}",
                    tail(&self.log, 30)
                ));
            }
            if let Ok(token) = token(&slot.home)
                && let Ok(response) = client.get(&url).bearer_auth(token).send().await
            {
                let status = response.status();
                last = response.text().await.unwrap_or_default();
                let health: serde_json::Value = serde_json::from_str(&last).unwrap_or_default();
                if status.is_success() && health["lifecycle"] == "ready" {
                    return Ok(());
                }
            }
            if Instant::now() > deadline {
                return Err(format!(
                    "the server was not ready after 90 s; last health: {last}\n{}",
                    tail(&self.log, 30)
                ));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    pub fn signal(&mut self, kill: bool) {
        #[cfg(unix)]
        if let Some(pid) = self.child.id() {
            // The child leads its own process group: nothing else is signalled.
            let signal = if kill { libc::SIGKILL } else { libc::SIGTERM };
            // SAFETY: `kill` has no memory effects; the group is this child's.
            unsafe { libc::kill(-(pid as i32), signal) };
        }
        #[cfg(not(unix))]
        if kill {
            let _ = self.child.start_kill();
        }
    }

    /// Closes stdin, which stops the server gracefully, and kills what is left.
    pub async fn stop(mut self) -> Result<(), String> {
        drop(self.child.stdin.take());
        let graceful = tokio::time::timeout(Duration::from_secs(20), self.child.wait()).await;
        self.signal(true);
        match graceful {
            Ok(_) => Ok(()),
            Err(_) => {
                let _ = self.child.wait().await;
                Err("the server did not stop within 20 s of stdin closing".to_owned())
            }
        }
    }

    pub async fn kill(mut self) {
        self.signal(true);
        let _ = self.child.wait().await;
    }
}

/// Stops processes that left the server's process group and still carry this
/// run's id. Nothing else.
#[cfg_attr(not(target_os = "linux"), expect(unused_variables))]
pub fn sweep(run_id: &str) {
    #[cfg(target_os = "linux")]
    {
        let marker = format!("NERVE_SCENARIO_RUN={run_id}");
        for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = entry.file_name().to_string_lossy().parse::<i32>().ok() else {
                continue;
            };
            let Ok(environment) = std::fs::read(entry.path().join("environ")) else {
                continue;
            };
            if pid as u32 != std::process::id()
                && environment
                    .split(|byte| *byte == 0)
                    .any(|variable| variable == marker.as_bytes())
            {
                // SAFETY: `kill` has no memory effects; the process is this run's.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        }
    }
}

/// A program of a scenario's `exec` step. On Windows it is Git's: `bash` alone
/// would be the one of WSL.
pub fn shell_program(name: &str) -> PathBuf {
    match std::env::var_os("ProgramFiles") {
        Some(programs) if cfg!(windows) => PathBuf::from(programs)
            .join("Git/usr/bin")
            .join(format!("{name}.exe")),
        _ => PathBuf::from(name),
    }
}

/// The local API token of a home.
pub fn token(home: &Path) -> Result<String, String> {
    let path = home.join("secrets/daemon-token");
    let token = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(token.trim().to_owned())
}

pub fn tail(path: &Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..]
        .iter()
        .map(|line| line.chars().take(600).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
