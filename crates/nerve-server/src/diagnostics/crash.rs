//! `crashes/<time>-crash_….json`, the reports the Logs tab and the supervisor read.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime};

use nerve_contracts::{
    ApplicationLogError, ApplicationLogSource, DaemonCrashReport, DaemonCrashReportKind,
    DaemonCrashReportRuntime,
};
use nerve_storage::files::{self, Durability, WriteOptions};
use serde_json::{Map, Value};

use super::ids;
use crate::access::clock;

/// Set by `main`, so uptime counts from the start of the process.
pub static PROCESS_START: LazyLock<Instant> = LazyLock::new(Instant::now);

pub struct Crash {
    pub kind: DaemonCrashReportKind,
    pub message: String,
    pub error: Option<String>,
    /// `None` is this process.
    pub pid: Option<u64>,
    pub uptime: Option<Duration>,
    pub context: Option<Map<String, Value>>,
}

impl Crash {
    pub fn new(kind: DaemonCrashReportKind, message: impl Into<String>) -> Self {
        Crash {
            kind,
            message: message.into(),
            error: None,
            pid: None,
            uptime: Some(PROCESS_START.elapsed()),
            context: None,
        }
    }

    pub fn error(mut self, error: impl std::fmt::Display) -> Self {
        self.error = Some(error.to_string());
        self
    }
}

pub fn directory(home: &Path) -> PathBuf {
    home.join("crashes")
}

/// Writes one report. It never fails; a fatal path has nowhere to report to.
pub fn write(home: &Path, crash: Crash) -> Option<PathBuf> {
    let ts = nerve_compat::date::to_iso_string(clock::system()())?;
    let id = ids::create("crash");
    let path = directory(home).join(format!("{}-{id}.json", ts.replace([':', '.'], "-")));
    let report = DaemonCrashReport {
        id,
        ts,
        source: ApplicationLogSource::Orchestrator,
        kind: crash.kind,
        message: crash.message,
        pid: Some(crash.pid.unwrap_or_else(|| std::process::id().into())),
        exit_code: None,
        signal: None,
        uptime_ms: crash.uptime.map(|uptime| uptime.as_millis() as u64),
        data_dir: Some(home.display().to_string()),
        error: crash.error.map(|message| ApplicationLogError {
            name: None,
            message,
            stack: None,
            cause: None,
        }),
        output_tail: None,
        context: crash.context,
        runtime: Some(runtime()),
    };
    let written = nerve_compat::json::stringify_pretty(&report)
        .map(String::into_bytes)
        .map_err(std::io::Error::from)
        .and_then(|mut bytes| {
            bytes.push(b'\n');
            let options = WriteOptions {
                mode: Some(0o600),
                durability: Durability::File,
            };
            files::atomic_write_blocking(&path, &bytes, options, Some(0o700))
        });
    match written {
        Ok(()) => Some(path),
        Err(error) => {
            use std::io::Write;
            let _ = writeln!(
                std::io::stderr(),
                "[nerve] failed to write crash report: {error}"
            );
            None
        }
    }
}

/// With the platform and architecture names Node uses; there is no Node here.
fn runtime() -> DaemonCrashReportRuntime {
    let platform = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    DaemonCrashReportRuntime {
        node: "n/a".to_owned(),
        platform: platform.to_owned(),
        arch: arch.to_owned(),
    }
}

/// Removes files older than the retention, and the folder when that empties it.
pub fn prune(home: &Path, retention_days: u64) -> std::io::Result<()> {
    let directory = directory(home);
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let cutoff = SystemTime::now() - Duration::from_secs(retention_days * 86_400);
    for entry in entries.flatten() {
        // Does not follow links.
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_file() && metadata.modified().is_ok_and(|time| time < cutoff) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let _ = std::fs::remove_dir(directory);
    Ok(())
}

#[cfg(test)]
#[path = "tests/crash.rs"]
mod tests;
