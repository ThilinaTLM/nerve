//! A Finder-launched macOS app gets a minimal `PATH`, so the daemon would not
//! find the user's tools. The login shell is asked for its own, which goes in
//! front of the inherited one (the Electron shell's `login-shell-path.ts`).

use std::process::{Command, Stdio};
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
    let output = run(shell, &format!("printf '%s' \"{START}$PATH{END}\""))?;
    merge(&output, &std::env::var("PATH").unwrap_or_default())
}

/// The shell's output, or `None` when it fails or takes too long.
fn run(shell: &str, script: &str) -> Option<String> {
    let mut child = Command::new(shell)
        .args(["-ilc", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // A profile can print more than a pipe holds.
    let reader = std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut output);
        output
    });
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = reader.join().ok()?;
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
