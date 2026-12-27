//! One window per Nerve home. The first process holds a lock and listens on a
//! local socket; a later launch hands it its folders and leaves. Both files
//! live in the runtime or temp directory, named by the home, never inside it
//! (a fresh home must stay empty).

use std::fs::{File, TryLockError};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use futures::channel::mpsc;
use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};
use serde_json::json;

/// The longest request a second launch may send.
const REQUEST_LIMIT: u64 = 256 * 1024;
/// How long to wait for a first process that has the lock but no socket yet.
const CONNECT_ATTEMPTS: u32 = 50;
const CONNECT_PAUSE: Duration = Duration::from_millis(100);
/// How long it may take to answer. Its listener runs on its own thread, so
/// only a stopped or wedged process stays silent.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 15 });

/// The claim on a home, held until the process exits.
pub struct Instance {
    _lock: File,
}

pub enum Claim {
    /// This process is the one; `requests` yields what later launches send
    /// (an empty list asks only for focus).
    First {
        instance: Instance,
        sender: mpsc::UnboundedSender<Vec<PathBuf>>,
        requests: mpsc::UnboundedReceiver<Vec<PathBuf>>,
    },
    /// Another process has the home and took the folders.
    Handed,
}

/// `profile` tells apart clients that keep separate state for one home
/// (`NERVE_GPUI_STORAGE`, as used by test drivers).
pub fn claim(home: &Path, profile: &str, folders: &[PathBuf]) -> Result<Claim> {
    claim_in(&runtime_dir()?, home, profile, folders)
}

fn claim_in(dir: &Path, home: &Path, profile: &str, folders: &[PathBuf]) -> Result<Claim> {
    let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let key = format!(
        "nerve-gpui-{:016x}",
        fnv1a(format!("{}\n{profile}", home.display()).as_bytes())
    );
    let lock_path = dir.join(format!("{key}.lock"));
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("opening {}", lock_path.display()))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            hand_over(dir, &key, folders)?;
            return Ok(Claim::Handed);
        }
        Err(TryLockError::Error(e)) => {
            return Err(e).with_context(|| format!("locking {}", lock_path.display()));
        }
    }
    // The lock is ours, so a socket file left behind is stale.
    #[cfg(unix)]
    let _ = std::fs::remove_file(socket_path(dir, &key));
    let listener = ListenerOptions::new()
        .name(socket_name(dir, &key)?)
        .create_sync()
        .context("listening for later launches")?;
    let (sender, requests) = mpsc::unbounded();
    let accepted = sender.clone();
    std::thread::Builder::new()
        .name("nerve-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let sender = accepted.clone();
                std::thread::spawn(move || receive(stream, &sender));
            }
        })
        .context("starting the instance listener")?;
    Ok(Claim::First {
        instance: Instance { _lock: lock },
        sender,
        requests,
    })
}

fn receive(stream: Stream, sender: &mpsc::UnboundedSender<Vec<PathBuf>>) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if (&mut reader)
        .take(REQUEST_LIMIT)
        .read_line(&mut line)
        .is_err()
    {
        return;
    }
    let Some(paths) = parse_request(&line) else {
        return;
    };
    if sender.unbounded_send(paths).is_ok() {
        let _ = reader.get_mut().write_all(b"ok\n");
    }
}

fn request(folders: &[PathBuf]) -> String {
    let paths: Vec<_> = folders.iter().map(|p| p.to_string_lossy()).collect();
    format!("{}\n", json!({ "paths": paths }))
}

fn parse_request(line: &str) -> Option<Vec<PathBuf>> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let paths = value.get("paths")?.as_array()?;
    Some(
        paths
            .iter()
            .filter_map(|p| p.as_str())
            .map(PathBuf::from)
            .collect(),
    )
}

fn hand_over(dir: &Path, key: &str, folders: &[PathBuf]) -> Result<()> {
    for _ in 0..CONNECT_ATTEMPTS {
        if let Ok(mut stream) = Stream::connect(socket_name(dir, key)?) {
            stream.write_all(request(folders).as_bytes())?;
            stream.flush()?;
            // On a thread: not every platform's socket takes a timeout.
            let (answered, answer) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut line = String::new();
                let _ = BufReader::new(stream).read_line(&mut line);
                let _ = answered.send(line);
            });
            if answer
                .recv_timeout(ANSWER_TIMEOUT)
                .is_ok_and(|line| line.trim() == "ok")
            {
                return Ok(());
            }
            break;
        }
        std::thread::sleep(CONNECT_PAUSE);
    }
    bail!("Nerve is already running for this home but does not answer. Quit it, then try again.")
}

#[cfg(unix)]
fn socket_path(dir: &Path, key: &str) -> PathBuf {
    dir.join(socket_file(key, cfg!(target_os = "macos")))
}

/// A socket's path holds 103 bytes on macOS, and its temporary folder already takes 49.
#[cfg(unix)]
fn socket_file(key: &str, macos: bool) -> String {
    let key = match key.strip_prefix("nerve-gpui-") {
        Some(short) if macos => short,
        _ => key,
    };
    format!("{key}.sock")
}

/// The folder in the temporary directory; on macOS as short for any user name.
fn temp_folder(user: &str, macos: bool) -> String {
    if macos {
        format!("nerve-{:08x}", fnv1a(user.as_bytes()) as u32)
    } else {
        format!("nerve-gpui-{user}")
    }
}

#[cfg(unix)]
fn socket_name(dir: &Path, key: &str) -> Result<Name<'static>> {
    use interprocess::local_socket::{GenericFilePath, ToFsName as _};
    Ok(socket_path(dir, key).to_fs_name::<GenericFilePath>()?)
}

#[cfg(not(unix))]
fn socket_name(_dir: &Path, key: &str) -> Result<Name<'static>> {
    use interprocess::local_socket::{GenericNamespaced, ToNsName as _};
    Ok(key.to_string().to_ns_name::<GenericNamespaced>()?)
}

/// `$XDG_RUNTIME_DIR`, else a directory of this user's in the temp directory.
fn runtime_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
        let dir = PathBuf::from(dir);
        if dir.is_dir() {
            return Ok(dir);
        }
    }
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(temp_folder(&user, cfg!(target_os = "macos")));
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .with_context(|| format!("{} belongs to another user", dir.display()))?;
    }
    Ok(dir)
}

/// A name that every build computes alike.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
#[path = "tests/instance.rs"]
mod tests;
