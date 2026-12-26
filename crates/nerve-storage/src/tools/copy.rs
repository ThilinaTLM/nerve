//! A disposable clone of a home.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::occupied;
use crate::StorageError;
use crate::db::rusqlite::{Connection, OpenFlags};
use crate::home::{HomeInspection, inspect_home};
use crate::lease::{DaemonFile, read_json_lossy};
use crate::lock::HomeLock;
use crate::paths::{self, HomePaths};

/// The active layout and managed assets: no daemon ownership, caches, backups or
/// discarded migration work.
const INCLUDED: [&str; 6] = ["manifest.json", "config", "secrets", "data", "agent", "tls"];

/// Copies `source` to `destination`, which must not exist. A failure removes the partial
/// copy. The source database is never checkpointed.
///
/// The copy still holds every OAuth sign-in: the caller removes them before it is used.
pub fn copy_home(source: &Path, destination: &Path) -> Result<(), StorageError> {
    let source = nerve_compat::path::realpath(source)?;
    if !source.is_dir() {
        return refuse("Source home must be a directory");
    }
    let requested = paths::normalize(&std::path::absolute(destination)?);
    let (Some(parent), Some(name)) = (requested.parent(), requested.file_name()) else {
        return refuse("Source and destination homes must not contain one another");
    };
    let parent = canonical(parent)?;
    let destination = parent.join(name);
    if overlap(&source, &destination) {
        return refuse("Source and destination homes must not contain one another");
    }
    let live = paths::user_home().join(".nerve");
    let live = nerve_compat::path::realpath(&live).unwrap_or(live);
    if overlap(&live, &destination) {
        return refuse("Clone destination must not contain or be inside the real Nerve home");
    }
    require_absent(&destination)?;
    let _source_lock = HomeLock::try_acquire(&source)?;
    require_readable_daemon_file(&source)?;
    match inspect_home(&source)? {
        HomeInspection::Current(_) => {}
        HomeInspection::Unsupported { reason, .. } => return Err(StorageError::Refused(reason)),
        _ => return refuse("Source is not an initialized Nerve home"),
    }
    crate::files::create_directories(&parent, Some(0o700))?;
    require_absent(&destination)?;
    let _destination_lock = HomeLock::try_acquire(&destination)?;
    crate::files::create_directories(&destination, Some(0o700))?;
    copy_contents(&source, &destination).inspect_err(|_| {
        // The copy failure is the one to report.
        let _ = fs::remove_dir_all(&destination);
    })
}

fn refuse<T>(reason: &str) -> Result<T, StorageError> {
    Err(StorageError::Refused(reason.to_owned()))
}

fn overlap(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// The real path of `path`, whose last parts may not exist yet.
fn canonical(path: &Path) -> io::Result<PathBuf> {
    match nerve_compat::path::realpath(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match (path.parent(), path.file_name()) {
                (Some(parent), Some(name)) => Ok(canonical(parent)?.join(name)),
                _ => Err(error),
            }
        }
        result => result,
    }
}

fn require_absent(destination: &Path) -> Result<(), StorageError> {
    if occupied(destination)? {
        return Err(StorageError::Refused(format!(
            "Clone destination already exists: {}",
            destination.display()
        )));
    }
    Ok(())
}

fn require_readable_daemon_file(home: &Path) -> Result<(), StorageError> {
    let path = HomePaths::new(home).daemon;
    if !occupied(&path)? {
        return Ok(());
    }
    match read_json_lossy(&path).and_then(|value| DaemonFile::parse(&value)) {
        Some(_) => Ok(()),
        None => refuse("The source daemon.json is invalid"),
    }
}

fn copy_contents(source: &Path, destination: &Path) -> Result<(), StorageError> {
    for entry in fs::read_dir(source)? {
        let name = entry?.file_name();
        if INCLUDED.iter().any(|included| name == *included) {
            copy_tree(&source.join(&name), &destination.join(&name))?;
        }
    }
    crate::files::set_mode(destination, 0o700)?;
    // As released: this file never exists, so no check runs.
    let database = destination.join("data/core.sqlite");
    if occupied(&database)? {
        quick_check(&database)?;
    }
    Ok(())
}

/// Copies files and directories with their modes. Links and special files are refused.
pub(super) fn copy_tree(from: &Path, to: &Path) -> Result<(), StorageError> {
    let metadata = fs::symlink_metadata(from)?;
    if metadata.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let name = entry?.file_name();
            copy_tree(&from.join(&name), &to.join(&name))?;
        }
        // Last, so that a read-only directory can still be filled.
        fs::set_permissions(to, metadata.permissions())?;
    } else if metadata.is_file() {
        fs::copy(from, to)?;
    } else {
        return Err(StorageError::Refused(format!(
            "Cannot safely clone linked or special storage content: {}",
            from.display()
        )));
    }
    Ok(())
}

fn quick_check(database: &Path) -> Result<(), StorageError> {
    if !fs::symlink_metadata(database)?.is_file() {
        return refuse("Copied core database is not a regular file");
    }
    let result = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(
        |connection| connection.query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0)),
    );
    match result {
        Ok(result) if result == "ok" => Ok(()),
        _ => refuse("Copied core database failed quick_check"),
    }
}

#[cfg(test)]
#[path = "tests/copy.rs"]
mod tests;
