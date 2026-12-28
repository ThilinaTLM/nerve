//! `<home>.startup.lock`, shared with every released server, the migrator and the tools.
//! Its format is frozen. Elapsed time alone never steals a lock.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::StorageError;
use crate::lease::{DaemonFile, read_json_lossy};
use crate::process;

const FORMAT: &str = "nerve-storage-migration-lock";
const POLL: Duration = Duration::from_millis(50);
/// How long startup waits. Migration and recovery do not wait.
pub const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);

/// The lock is a sibling of the home: it must exist before the home does. A trailing
/// separator would put it inside.
pub fn lock_path(home: &Path) -> PathBuf {
    let bytes = home.as_os_str().as_encoded_bytes();
    let root = home
        .ancestors()
        .last()
        .filter(|root| root.has_root())
        .map_or(0, |root| root.as_os_str().len());
    let mut end = bytes.len();
    while end > root && std::path::is_separator(char::from(bytes[end - 1])) {
        end -= 1;
    }
    // SAFETY: the slice ends before an ASCII separator or at the end, both of which are
    // boundaries of the encoded string.
    let mut path =
        OsString::from(unsafe { std::ffi::OsStr::from_encoded_bytes_unchecked(&bytes[..end]) });
    path.push(".startup.lock");
    path.into()
}

struct Owner {
    pid: f64,
    token: String,
    acquired_at: String,
    /// A bare process id of a release before lock documents: no acquisition time.
    legacy: bool,
}

/// Held until dropped.
#[derive(Debug)]
pub struct HomeLock {
    path: PathBuf,
    home: PathBuf,
    token: String,
}

impl HomeLock {
    /// Waits up to `timeout` for a live owner. A stale lock is reclaimed at once; an
    /// unreadable one never is.
    pub async fn acquire(
        home: &Path,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<HomeLock, StorageError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if cancel.is_cancelled() {
                return Err(StorageError::Cancelled);
            }
            match Self::attempt(home)? {
                Attempt::Acquired(lock) => return Ok(lock),
                Attempt::Retry => continue,
                Attempt::Busy(message) => {
                    if tokio::time::Instant::now() >= deadline {
                        return Err(StorageError::HomeLocked(message));
                    }
                }
            }
            tokio::select! {
                () = tokio::time::sleep(POLL) => {}
                () = cancel.cancelled() => return Err(StorageError::Cancelled),
            }
        }
    }

    /// [`HomeLock::acquire`] without waiting.
    pub fn try_acquire(home: &Path) -> Result<HomeLock, StorageError> {
        loop {
            match Self::attempt(home)? {
                Attempt::Acquired(lock) => return Ok(lock),
                Attempt::Retry => {}
                Attempt::Busy(message) => return Err(StorageError::HomeLocked(message)),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    fn attempt(home: &Path) -> Result<Attempt, StorageError> {
        let path = lock_path(home);
        match create(&path) {
            Ok(token) => {
                // Dropping it releases the file when the check refuses.
                let lock = HomeLock {
                    path,
                    home: home.to_path_buf(),
                    token,
                };
                refuse_live_daemon(home)?;
                Ok(Attempt::Acquired(lock))
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let Some(owner) = read_owner(&path) else {
                    return Ok(Attempt::Busy(
                        "Nerve storage has an unreadable lock; remove it only after confirming no process owns the home."
                            .into(),
                    ));
                };
                if !owner_alive(&owner) {
                    // Conditional on the token, so a newer lock is not deleted.
                    remove_owned(&path, &owner.token)?;
                    return Ok(Attempt::Retry);
                }
                Ok(Attempt::Busy(format!(
                    "Nerve storage is locked by live process {}.",
                    nerve_compat::number::to_js_string(owner.pid)
                )))
            }
            Err(error) => Err(error.into()),
        }
    }
}

impl Drop for HomeLock {
    fn drop(&mut self) {
        if let Err(error) = remove_owned(&self.path, &self.token) {
            tracing::warn!(%error, "could not release the storage lock {}", self.path.display());
        }
    }
}

enum Attempt {
    Acquired(HomeLock),
    Retry,
    Busy(String),
}

/// Creates the lock exclusively and returns its token.
fn create(path: &Path) -> io::Result<String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    crate::files::set_open_mode(&mut options, Some(0o600));
    let mut file = options.open(path)?;
    let token = crate::random::uuid();
    let document = serde_json::json!({
        "format": FORMAT,
        "version": 1,
        "pid": std::process::id(),
        "token": token,
        "acquiredAt": crate::time::now_iso(),
    });
    let mut text = nerve_compat::json::stringify_value(&document);
    text.push('\n');
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(token)
}

/// The lock is dropped after storage is ready; from then on the lease protects the home.
fn refuse_live_daemon(home: &Path) -> Result<(), StorageError> {
    let Some(lease) = read_json_lossy(&home.join("daemon.json"))
        .as_ref()
        .and_then(DaemonFile::parse)
    else {
        return Ok(());
    };
    let alive = |pid| process::may_be_owner(process::signal(pid));
    if lease.pid != f64::from(std::process::id()) && lease.owner_alive(alive) {
        return Err(StorageError::HomeLocked(format!(
            "A live Nerve daemon ({}) is using this home.",
            nerve_compat::number::to_js_string(lease.pid)
        )));
    }
    Ok(())
}

fn owner_alive(owner: &Owner) -> bool {
    if !owner.legacy
        && (process::recorded_before_boot(&owner.acquired_at)
            || process::started_after(owner.pid, &owner.acquired_at))
    {
        return false;
    }
    process::may_be_owner(process::signal(owner.pid))
}

/// `None` when the owner is unknown. A file that is not JSON but is a number is the lock of
/// an old release; one that is valid JSON of another shape, such as `123`, is unreadable.
fn read_owner(path: &Path) -> Option<Owner> {
    let bytes = fs::read(path).ok()?;
    let raw = nerve_compat::text::decode_utf8(&bytes);
    let Ok(value) = serde_json::from_str::<Value>(&raw) else {
        let text = nerve_compat::text::trim(&raw);
        let pid = nerve_compat::number::parse_number(text);
        return (pid.fract() == 0.0 && pid > 0.0).then(|| Owner {
            pid,
            token: format!("legacy:{text}"),
            acquired_at: String::new(),
            legacy: true,
        });
    };
    if value.get("format")?.as_str()? != FORMAT || value.get("version")?.as_f64()? != 1.0 {
        return None;
    }
    let pid = value
        .get("pid")?
        .as_f64()
        .filter(|pid| pid.fract() == 0.0)?;
    let token = value.get("token")?.as_str()?.to_owned();
    Some(Owner {
        pid,
        legacy: token.starts_with("legacy:"),
        acquired_at: value.get("acquiredAt")?.as_str()?.to_owned(),
        token,
    })
}

fn remove_owned(path: &Path, token: &str) -> io::Result<()> {
    if read_owner(path).is_some_and(|owner| owner.token == token) {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/lock.rs"]
mod tests;
