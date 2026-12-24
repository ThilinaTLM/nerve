//! The log directory of each launch under the launch log root. Blocking.

use std::collections::HashSet;
use std::fs::{self, DirBuilder};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use nerve_contracts::{
    LaunchLogEvent, LaunchLogEventRaw, LaunchLogEventRawFidelity, LaunchLogEventStream,
};
use nerve_storage::files::rename_with_retry_blocking;

use crate::ServiceError;

pub struct LogBundlePaths {
    pub dir: PathBuf,
    pub events: PathBuf,
    pub stdout: PathBuf,
    pub stderr: PathBuf,
    pub combined: PathBuf,
}

#[derive(Clone, Debug)]
pub struct LogBundleStore {
    root: PathBuf,
}

/// `^launch_[A-Za-z0-9_-]+$`
fn is_launch_id(id: &str) -> bool {
    id.strip_prefix("launch_").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    })
}

impl LogBundleStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn paths(&self, launch_id: &str) -> Result<LogBundlePaths, ServiceError> {
        if !is_launch_id(launch_id) {
            return Err(ServiceError::internal("Invalid launch ID."));
        }
        let dir = self.root.join(launch_id);
        Ok(LogBundlePaths {
            events: dir.join("events.jsonl"),
            stdout: dir.join("stdout.txt"),
            stderr: dir.join("stderr.txt"),
            combined: dir.join("combined.txt"),
            dir,
        })
    }

    pub fn initialize(&self, launch_id: &str) -> Result<LogBundlePaths, ServiceError> {
        let paths = self.paths(launch_id)?;
        create_dirs(&paths.dir)?;
        Ok(paths)
    }

    /// Turns the single `<id>.logs.jsonl` of old data into a bundle.
    pub fn migrate_legacy(&self, launch_id: &str) -> Result<(), ServiceError> {
        let paths = self.paths(launch_id)?;
        let legacy = self.root.join(format!("{launch_id}.logs.jsonl"));
        let Ok(raw) = fs::read(&legacy) else {
            self.initialize(launch_id)?;
            return Ok(());
        };
        let staging = self
            .root
            .join(format!(".{launch_id}.staging-{}", uuid::Uuid::new_v4()));
        create_dirs(&staging)?;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut events = Vec::new();
        for line in String::from_utf8_lossy(&raw).split('\n') {
            let Ok(mut event) = serde_json::from_str::<LaunchLogEvent>(line) else {
                continue;
            };
            let stream = match event.stream {
                LaunchLogEventStream::Stdout => &mut stdout,
                LaunchLogEventStream::Stderr => &mut stderr,
            };
            let start = stream.len() as u64;
            stream.extend_from_slice(event.line.as_bytes());
            stream.push(b'\n');
            event.raw = Some(LaunchLogEventRaw {
                start,
                end: stream.len() as u64,
                terminator_bytes: 1,
                fidelity: LaunchLogEventRawFidelity::Reconstructed,
            });
            events.extend_from_slice(
                nerve_compat::json::stringify(&event)
                    .map_err(|error| ServiceError::internal(error.to_string()))?
                    .as_bytes(),
            );
            events.push(b'\n');
        }
        write_private(&staging.join("stdout.txt"), &stdout)?;
        write_private(&staging.join("stderr.txt"), &stderr)?;
        write_private(&staging.join("events.jsonl"), &events)?;
        remove_tree(&paths.dir)?;
        rename_with_retry_blocking(&staging, &paths.dir)?;
        remove_file_if_present(&legacy)?;
        Ok(())
    }

    /// Restores or removes what an interrupted migration or removal left, and removes
    /// bundles of launches that no longer exist.
    pub fn reconcile(&self, valid: &HashSet<String>) -> Result<(), ServiceError> {
        create_dirs(&self.root)?;
        let mut entries = fs::read_dir(&self.root)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let transient = name.strip_prefix('.').and_then(|rest| {
                let (id, suffix) = rest.split_once('.')?;
                (suffix.starts_with("staging-") || suffix.starts_with("tombstone-"))
                    .then_some(id)
                    .filter(|id| is_launch_id(id))
            });
            if let Some(launch_id) = transient {
                let target = self.paths(launch_id)?.dir;
                let restored = valid.contains(launch_id)
                    && !target.exists()
                    && rename_with_retry_blocking(&entry.path(), &target).is_ok();
                if !restored {
                    remove_tree(&entry.path())?;
                }
            } else if is_launch_id(&name) && !valid.contains(&name) {
                remove_tree(&entry.path())?;
            }
        }
        Ok(())
    }

    pub fn remove(&self, launch_id: &str) -> Result<(), ServiceError> {
        let paths = self.paths(launch_id)?;
        let tombstone = self
            .root
            .join(format!(".{launch_id}.tombstone-{}", uuid::Uuid::new_v4()));
        match rename_with_retry_blocking(&paths.dir, &tombstone) {
            Ok(()) => remove_tree(&tombstone)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        remove_file_if_present(&self.root.join(format!("{launch_id}.logs.jsonl")))?;
        Ok(())
    }
}

fn create_dirs(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}

fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn remove_file_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
