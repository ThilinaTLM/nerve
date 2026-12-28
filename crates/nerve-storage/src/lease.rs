//! `daemon.json`: which daemon serves the home. Written without fsync, because it is cheap
//! and rebuilt by the next start.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::StorageError;
use crate::files::{Durability, WriteOptions, atomic_write_blocking};
use crate::process::{self, Signal};

const HEARTBEAT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileHttps {
    pub port: f64,
    pub url: String,
    pub ca_cert_url: String,
}

/// The lease as released servers, the desktop and the clients read it. Fields are written in
/// this order.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonFile {
    pub daemon_id: String,
    #[serde(serialize_with = "js_number")]
    pub pid: f64,
    pub host: String,
    #[serde(serialize_with = "js_number")]
    pub port: f64,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile_https: Option<MobileHttps>,
    pub started_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_heartbeat_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crash_reported_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crash_report_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub argv: Option<Vec<String>>,
    pub data_dir: String,
    pub version: String,
}

fn js_number<S: serde::Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f64(*value)
    }
}

impl DaemonFile {
    /// `None` for what the released schema rejects. Unknown fields are dropped.
    pub fn parse(value: &Value) -> Option<DaemonFile> {
        let object = value.as_object()?;
        let text = |key: &str| object.get(key)?.as_str().map(str::to_owned);
        let optional = |key: &str| match object.get(key) {
            None => Some(None),
            Some(value) => value.as_str().map(|text| Some(text.to_owned())),
        };
        let time = |value: Option<String>| match value {
            Some(text) if !crate::time::is_utc_datetime(&text) => None,
            other => Some(other),
        };
        let positive = |value: &Value| value.as_f64().filter(|n| n.fract() == 0.0 && *n > 0.0);
        let mobile_https = match object.get("mobileHttps") {
            None => None,
            Some(value) => Some(MobileHttps {
                port: positive(value.get("port")?)?,
                url: value
                    .get("url")?
                    .as_str()
                    .filter(|url| is_url(url))?
                    .to_owned(),
                ca_cert_url: value
                    .get("caCertUrl")?
                    .as_str()
                    .filter(|url| is_url(url))?
                    .to_owned(),
            }),
        };
        let argv = match object.get("argv") {
            None => None,
            Some(value) => Some(
                value
                    .as_array()?
                    .iter()
                    .map(|item| item.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()?,
            ),
        };
        Some(DaemonFile {
            daemon_id: text("daemonId").filter(|id| id.starts_with("daemon_"))?,
            pid: positive(object.get("pid")?)?,
            host: text("host")?,
            port: positive(object.get("port")?)?,
            url: text("url").filter(|url| is_url(url))?,
            mobile_https,
            started_at: time(Some(text("startedAt")?))??,
            last_heartbeat_at: time(optional("lastHeartbeatAt")?)?,
            crash_reported_at: time(optional("crashReportedAt")?)?,
            crash_report_path: optional("crashReportPath")?,
            argv,
            data_dir: text("dataDir")?,
            version: text("version")?,
        })
    }

    pub(crate) fn owner_alive(&self, alive: impl Fn(f64) -> bool) -> bool {
        let recorded = self.last_heartbeat_at.as_ref().unwrap_or(&self.started_at);
        !process::recorded_before_boot(recorded)
            && !process::started_after(self.pid, recorded)
            && alive(self.pid)
    }
}

/// Enough of `new URL(text)`: a scheme and a rest.
fn is_url(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

/// A daemon that ended without cleaning up and was not yet reported. The server writes the
/// `previousUncleanExit` crash report from it.
#[derive(Debug, Clone, PartialEq)]
pub struct StaleLease {
    /// The record as it was read: the report's `previousRuntime`.
    pub previous: Value,
    pub last_heartbeat_at: Option<String>,
}

#[derive(Default)]
struct State {
    lease: Option<DaemonFile>,
    closed: bool,
}

struct Shared {
    path: PathBuf,
    state: Mutex<State>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The caller holds the state lock, so writes are ordered and none follows `close`.
    fn write(&self, lease: &DaemonFile) -> io::Result<()> {
        let mut text = nerve_compat::json::stringify_pretty(lease)?;
        text.push('\n');
        let options = WriteOptions {
            mode: Some(0o600),
            durability: Durability::None,
        };
        atomic_write_blocking(&self.path, text.as_bytes(), options, Some(0o700))
    }
}

/// The claim on a home. Dropping it stops the heartbeat and leaves the file, which the next
/// start sees as an unclean exit; [`DaemonLease::close`] removes it.
pub struct DaemonLease {
    shared: Arc<Shared>,
    heartbeat: tokio::task::JoinHandle<()>,
}

impl DaemonLease {
    /// Takes the home over from a dead daemon, or fails with `LeaseConflict`. An unreadable
    /// lease is deleted silently. Needs a Tokio runtime for the heartbeat.
    pub fn claim(home: &Path) -> Result<(DaemonLease, Vec<StaleLease>), StorageError> {
        let path = home.join("daemon.json");
        let mut stale = Vec::new();
        if let Some(previous) = read_json_lossy(&path).as_ref().and_then(DaemonFile::parse) {
            // Stricter than the home lock: any signal error means dead, and our own pid
            // is a conflict.
            let alive = |pid| process::signal(pid) == Signal::Delivered;
            // Our own pid on a record older than this process was used again.
            let recorded = previous.last_heartbeat_at.as_ref();
            let ours = previous.pid == f64::from(std::process::id())
                && !process::started_after(previous.pid, recorded.unwrap_or(&previous.started_at));
            if ours || previous.owner_alive(alive) {
                return Err(StorageError::LeaseConflict);
            }
            if previous.crash_reported_at.is_none() {
                stale.push(StaleLease {
                    last_heartbeat_at: previous.last_heartbeat_at.clone(),
                    previous: serde_json::to_value(&previous).map_err(io::Error::from)?,
                });
            }
        }
        stale.extend(take_legacy_marker(home)?);
        remove(&path)?;

        let shared = Arc::new(Shared {
            path,
            state: Mutex::default(),
        });
        let beating = Arc::clone(&shared);
        let heartbeat = tokio::spawn(async move {
            let mut ticks =
                tokio::time::interval_at(tokio::time::Instant::now() + HEARTBEAT, HEARTBEAT);
            loop {
                ticks.tick().await;
                let mut state = beating.state();
                if let Some(lease) = state.lease.as_mut() {
                    lease.last_heartbeat_at = Some(crate::time::now_iso());
                    if let Err(error) = beating.write(lease) {
                        tracing::warn!(%error, "could not write the daemon heartbeat");
                    }
                }
            }
        });
        Ok((DaemonLease { shared, heartbeat }, stale))
    }

    /// Writes the lease. The crash marks and the first `argv` survive a republish.
    pub fn publish(&self, mut daemon: DaemonFile) -> io::Result<()> {
        let mut state = self.shared.state();
        if state.closed {
            return Ok(());
        }
        let previous = state.lease.take();
        daemon.last_heartbeat_at = Some(crate::time::now_iso());
        daemon.crash_reported_at = previous.as_ref().and_then(|p| p.crash_reported_at.clone());
        daemon.crash_report_path = previous.as_ref().and_then(|p| p.crash_report_path.clone());
        daemon.argv = previous.and_then(|p| p.argv).or_else(|| {
            daemon.argv.or_else(|| {
                Some(
                    std::env::args_os()
                        .skip(1)
                        .map(|argument| argument.to_string_lossy().into_owned())
                        .collect(),
                )
            })
        });
        let written = self.shared.write(&daemon);
        state.lease = Some(daemon);
        written
    }

    /// Synchronous, for the fatal path.
    pub fn mark_crash_reported(&self, report: &str) -> io::Result<()> {
        let mut state = self.shared.state();
        let Some(lease) = state.lease.as_mut() else {
            return Ok(());
        };
        lease.last_heartbeat_at = Some(crate::time::now_iso());
        lease.crash_reported_at = Some(crate::time::now_iso());
        lease.crash_report_path = Some(report.to_owned());
        self.shared.write(lease)
    }

    /// Removes the lease. No late heartbeat recreates it.
    pub fn close(&self) -> io::Result<()> {
        self.heartbeat.abort();
        let mut state = self.shared.state();
        state.closed = true;
        state.lease = None;
        remove(&self.shared.path)
    }
}

impl Drop for DaemonLease {
    fn drop(&mut self) {
        self.heartbeat.abort();
    }
}

/// The marker of 0.34: reported once, then deleted with its folder if that is empty.
fn take_legacy_marker(home: &Path) -> io::Result<Option<StaleLease>> {
    let folder = home.join("runtime");
    let path = folder.join("orchestrator-runtime.json");
    let stale = read_json_lossy(&path).and_then(|value| {
        let pid = value
            .get("pid")?
            .as_f64()
            .filter(|pid| pid.fract() == 0.0)?;
        value.get("startedAt")?.as_str()?;
        let heartbeat = value.get("lastHeartbeatAt")?.as_str()?.to_owned();
        let unreported =
            !truthy(value.get("cleanShutdown")) && !truthy(value.get("crashReportedAt"));
        let dead =
            pid != f64::from(std::process::id()) && process::signal(pid) != Signal::Delivered;
        (unreported && dead).then_some(StaleLease {
            last_heartbeat_at: Some(heartbeat),
            previous: value,
        })
    });
    remove(&path)?;
    // Unrecognized content stays.
    let _ = fs::remove_dir(&folder);
    Ok(stale)
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

/// `None` for a file that is missing, unreadable or not JSON.
pub(crate) fn read_json_lossy(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    nerve_compat::json::parse(&nerve_compat::text::decode_utf8(&bytes)).ok()
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "tests/lease.rs"]
mod tests;
