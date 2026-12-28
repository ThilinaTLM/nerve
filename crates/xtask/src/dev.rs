//! `xtask dev [--slot N] [--release|--perf] [app args]`: builds the server and
//! the client and runs both on a development slot. `xtask server [--slot N]` is
//! the server alone. A daemon that already runs for the slot is used as it is;
//! only a server started here is stopped here.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::run::{cargo, repository_root, run};
use crate::slot::Slot;

#[derive(Clone, Copy, PartialEq)]
pub enum Profile {
    Debug,
    Release,
    Perf,
}

impl Profile {
    fn folder(self) -> &'static str {
        match self {
            Profile::Debug => "debug",
            Profile::Release => "release",
            Profile::Perf => "profiling",
        }
    }
}

pub fn run_dev(args: &[String]) -> Result<(), String> {
    let mut args: Vec<String> = args.iter().filter(|a| *a != "--").cloned().collect();
    let slot = Slot::from_args(&repository_root(), &mut args)?;
    let profile = match (take(&mut args, "--release"), take(&mut args, "--perf")) {
        (true, true) => return Err("--perf already has release speed".to_owned()),
        (true, false) => Profile::Release,
        (false, true) => Profile::Perf,
        (false, false) => Profile::Debug,
    };
    build_server(profile)?;
    let mut client = cargo(["build", "-p", "nerve-desktop"]);
    match profile {
        Profile::Release => {
            client.arg("--release");
        }
        Profile::Perf => {
            client.args(["--profile", "profiling", "--features", "perf"]);
        }
        Profile::Debug => {}
    }
    run(client)?;

    let server = start(&slot, profile)?;
    let mut app = Command::new(binary(profile, "nerve-gpui"));
    app.current_dir(repository_root());
    slot.apply(&mut app);
    app.arg("--home")
        .arg(&slot.home)
        .arg("--attach")
        .args(&args);
    if profile == Profile::Perf {
        let trace = perf_trace(slot.number)?;
        println!("performance trace: {}", trace.display());
        app.env("NERVE_GPUI_PERF", trace);
    }
    let result = run(app);
    if let Some(server) = server {
        server.stop();
    }
    result
}

pub fn run_server(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let slot = Slot::from_args(&repository_root(), &mut args)?;
    let profile = if take(&mut args, "--release") {
        Profile::Release
    } else {
        Profile::Debug
    };
    if !args.is_empty() {
        return Err("usage: xtask server [--slot N] [--release]".to_owned());
    }
    build_server(profile)?;
    match start(&slot, profile)? {
        // Ctrl-C reaches the server too: it is in our process group.
        Some(mut server) => server.wait(),
        None => {
            println!("the slot's daemon already runs");
            Ok(())
        }
    }
}

fn take(args: &mut Vec<String>, flag: &str) -> bool {
    let before = args.len();
    args.retain(|arg| arg != flag);
    args.len() != before
}

pub fn build_server(profile: Profile) -> Result<(), String> {
    crate::js::build(&crate::js::assets_dir())?;
    let mut server = cargo(["build", "-p", "nerve-server"]);
    match profile {
        Profile::Release => {
            server.arg("--release");
        }
        Profile::Perf => {
            server.args(["--profile", "profiling"]);
        }
        Profile::Debug => {}
    }
    run(server)
}

pub fn binary(profile: Profile, name: &str) -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| repository_root().join("target"), PathBuf::from);
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    repository_root()
        .join(target)
        .join(profile.folder())
        .join(name)
}

fn perf_trace(slot: u16) -> Result<PathBuf, String> {
    let folder = repository_root().join("target/ui-driver/perf");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    Ok(folder.join(format!("slot-{slot}-{seconds}.jsonl")))
}

/// The server we started. Closing its input asks it to stop.
pub struct Server(Child);

impl Server {
    fn wait(&mut self) -> Result<(), String> {
        // `Child::wait` would close the input first.
        let input = self.0.stdin.take();
        let status = self.0.wait().map_err(|e| e.to_string());
        drop(input);
        match status? {
            status if status.success() => Ok(()),
            status => Err(format!("the server ended with {status}")),
        }
    }

    pub fn stop(mut self) {
        drop(self.0.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if matches!(self.0.try_wait(), Ok(Some(_)) | Err(_)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Whether systemd can start the server in a scope of its own, as the desktop app does.
/// There it can keep agent commands from slowing down Nerve and other apps.
fn delegated_scope() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("NERVE_ALLOW_UNCONTAINED_PROCESSES").is_none_or(|value| value != "1")
        && Command::new("systemd-run")
            .args(["--user", "--scope", "--quiet", "--collect", "true"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
}

/// `systemd-run --scope` becomes the server, so its process and stdin are the server's.
fn server_command(server: PathBuf, scoped: bool) -> Command {
    if !scoped {
        return Command::new(server);
    }
    let mut command = Command::new("systemd-run");
    command
        .args(["--user", "--scope", "--quiet", "--collect"])
        .args(["--property=Delegate=yes", "--property=CPUWeight=25", "--"])
        .arg(server);
    command
}

/// Starts the slot's server and waits until it is ready; `None` when one runs.
pub fn start(slot: &Slot, profile: Profile) -> Result<Option<Server>, String> {
    if slot.preflight()? {
        println!(
            "using the daemon that already runs for slot {}",
            slot.number
        );
        return Ok(None);
    }
    let scoped = delegated_scope();
    let mut command = server_command(binary(profile, "nerve-server"), scoped);
    command.current_dir(repository_root()).stdin(Stdio::piped());
    slot.apply(&mut command);
    if scoped {
        command.env("NERVE_LINUX_DELEGATED_CGROUP", "1");
    }
    command
        .env("NERVE_ASSETS_DIR", crate::js::assets_dir())
        .env("NERVE_SHUTDOWN_ON_STDIN_CLOSE", "1");
    let mut server = Server(command.spawn().map_err(|e| format!("the server: {e}"))?);
    let deadline = Instant::now() + Duration::from_secs(120);
    while !slot.healthy() {
        if let Ok(Some(status)) = server.0.try_wait() {
            return Err(format!(
                "the server ended with {status} before it was ready"
            ));
        }
        if Instant::now() > deadline {
            server.stop();
            return Err("the server was not ready within two minutes".to_owned());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    println!(
        "slot {}: {} on HTTP {} and HTTPS {}",
        slot.number,
        slot.home.display(),
        slot.http,
        slot.https
    );
    Ok(Some(server))
}
