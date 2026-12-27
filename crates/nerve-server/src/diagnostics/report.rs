//! SIGUSR2 writes `crashes/report.<date>.<time>.<pid>.<n>.json`: what the
//! supervisor collects from a daemon that stopped answering. A plain thread does
//! it, so a blocked runtime cannot stop it.

#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

#[cfg(unix)]
use serde_json::{Value, json};
use tokio::runtime::Handle;

#[cfg(unix)]
use super::crash;
#[cfg(unix)]
use crate::access::clock;

/// Set once the runtime exists. Reading its metrics takes no lock of it.
pub static RUNTIME: OnceLock<Handle> = OnceLock::new();

/// Must run before the supervisor can send the signal: unhandled, it kills.
#[cfg(unix)]
pub fn install(home: PathBuf) -> std::io::Result<()> {
    let mut signals = signal_hook::iterator::Signals::new([signal_hook::consts::SIGUSR2])?;
    std::thread::Builder::new()
        .name("report-signal".to_owned())
        .spawn(move || {
            for (number, _) in signals.forever().enumerate() {
                if let Err(error) = write(&home, number + 1) {
                    use std::io::Write;
                    let _ = writeln!(
                        std::io::stderr(),
                        "[nerve] failed to write diagnostic report: {error}"
                    );
                }
            }
        })?;
    Ok(())
}

#[cfg(not(unix))]
pub fn install(_: PathBuf) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn write(home: &Path, number: usize) -> std::io::Result<PathBuf> {
    let now = nerve_compat::date::to_iso_string(clock::system()()).unwrap_or_default();
    // `2026-01-31T10:20:30.000Z` as `20260131.102030`.
    let digits: String = now.chars().filter(char::is_ascii_digit).collect();
    let (date, time) = (
        digits.get(..8).unwrap_or_default(),
        digits.get(8..14).unwrap_or_default(),
    );
    let pid = std::process::id();
    let path = crash::directory(home).join(format!("report.{date}.{time}.{pid}.{number}.json"));
    let mut report = json!({
        "header": {
            "event": "SIGUSR2",
            "nerveVersion": crate::lifecycle::VERSION,
            "processId": pid,
            "dumpEventTimeStamp": now,
            "uptimeSeconds": crash::PROCESS_START.elapsed().as_secs(),
        },
        "memory": process_status(),
        "runtime": RUNTIME.get().map(|handle| {
            let metrics = handle.metrics();
            json!({
                "workers": metrics.num_workers(),
                "aliveTasks": metrics.num_alive_tasks(),
                "globalQueueDepth": metrics.global_queue_depth(),
            })
        }),
    });
    let threads = threads();
    if !threads.is_empty() {
        report["threads"] = threads.into();
    }
    let bytes = nerve_compat::json::stringify_pretty(&report).map(String::into_bytes)?;
    // By rename, so the supervisor never reads half a report.
    let options = nerve_storage::files::WriteOptions::private();
    nerve_storage::files::atomic_write_blocking(&path, &bytes, options, Some(0o700))?;
    Ok(path)
}

/// The `Vm*` figures `/proc/self/status` has on Linux, from the system on macOS.
#[cfg(target_os = "macos")]
fn process_status() -> Value {
    match super::usage::task_memory() {
        Some((resident, size)) => json!({
            "VmRSS": format!("{} kB", resident / 1024),
            "VmSize": format!("{} kB", size / 1024),
        }),
        None => json!({}),
    }
}

/// The `Vm*` lines of `/proc/self/status`; empty elsewhere.
#[cfg(all(unix, not(target_os = "macos")))]
fn process_status() -> Value {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .filter(|line| line.starts_with("Vm"))
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_owned(), Value::from(value.trim())))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[cfg(unix)]
fn threads() -> Vec<Value> {
    let Ok(tasks) = std::fs::read_dir("/proc/self/task") else {
        return Vec::new();
    };
    let read = |path: PathBuf| {
        std::fs::read_to_string(path)
            .map(|text| text.trim().to_owned())
            .ok()
    };
    tasks
        .flatten()
        .map(|task| {
            let directory = task.path();
            let state = read(directory.join("status")).and_then(|status| {
                status
                    .lines()
                    .find_map(|line| Some(line.strip_prefix("State:")?.trim().to_owned()))
            });
            json!({
                "id": task.file_name().to_string_lossy(),
                "name": read(directory.join("comm")),
                "state": state,
                "waitChannel": read(directory.join("wchan")),
            })
        })
        .collect()
}
