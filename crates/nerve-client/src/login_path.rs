//! A Finder-launched macOS app gets a minimal `PATH`, so the daemon would not
//! find the user's tools. The login shell is asked for its own, which goes in
//! front of the inherited one (the Electron shell's `login-shell-path.ts`).

use std::io::Read as _;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const START: &str = "__NERVE_PATH_START_7f3a9c__";
const END: &str = "__NERVE_PATH_END_7f3a9c__";
const TIMEOUT: Duration = Duration::from_secs(3);

/// The `PATH` for a daemon started from macOS; `None` when nothing changes or
/// the shell cannot be asked.
pub(crate) fn login_shell_path() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let shell = std::env::var("SHELL").unwrap_or_default();
    let shell = shell.trim();
    let shell = if shell.is_empty() { "/bin/zsh" } else { shell };
    let mut command = Command::new(shell);
    command.args(["-ilc", &format!("printf '%s' \"{START}$PATH{END}\"")]);
    let output = read_until_end(command, TIMEOUT)?;
    merge(&output, &std::env::var("PATH").unwrap_or_default())
}

/// The command's output up to [`END`], its end or `timeout`, whichever comes first.
/// The end of the output alone may never come: a profile can leave a background
/// process that holds it.
fn read_until_end(mut command: Command, timeout: Duration) -> Option<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // A thread, so that a read cannot outlast the timeout.
    let (sender, chunks) = mpsc::channel();
    std::thread::spawn(move || {
        let mut chunk = [0; 4096];
        while let Ok(read @ 1..) = stdout.read(&mut chunk) {
            if sender.send(chunk[..read].to_vec()).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + timeout;
    let mut output = Vec::new();
    while !output.windows(END.len()).any(|at| at == END.as_bytes()) {
        let left = deadline.saturating_duration_since(Instant::now());
        match chunks.recv_timeout(left) {
            Ok(chunk) => output.extend(chunk),
            Err(_) => break,
        }
    }
    // Let it finish by itself (a shell writes its history), but no longer than allowed.
    while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    Some(String::from_utf8_lossy(&output).into_owned())
}

/// The path between the markers, merged ahead of `current` without repeats.
fn merge(output: &str, current: &str) -> Option<String> {
    let start = output.rfind(START)? + START.len();
    let end = start + output[start..].find(END)?;
    let login = output[start..end].trim();
    if login.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in login.split(':').chain(current.split(':')) {
        if !part.is_empty() && !parts.contains(&part) {
            parts.push(part);
        }
    }
    let merged = parts.join(":");
    (merged != current).then_some(merged)
}

#[cfg(test)]
#[path = "tests/login_path.rs"]
mod tests;
