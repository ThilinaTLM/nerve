//! Keeps one append handle per log file of a running launch.

use std::collections::HashMap;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use nerve_contracts::{LaunchLogEvent, LaunchLogEventStream};

use super::index::{IndexEntry, Indexes};

#[derive(Clone, Debug)]
pub struct LogFiles {
    pub stdout: PathBuf,
    pub stderr: PathBuf,
    pub combined: Option<PathBuf>,
    pub events: PathBuf,
}

struct OpenFile {
    file: File,
    size: u64,
}

/// `close` syncs and releases the handles; a later append reopens them.
pub(crate) struct LogWriter {
    pub files: LogFiles,
    open: HashMap<PathBuf, OpenFile>,
}

impl LogWriter {
    pub(crate) fn new(files: LogFiles) -> Self {
        Self {
            files,
            open: HashMap::new(),
        }
    }

    pub(crate) fn append_output(
        &mut self,
        stream: &LaunchLogEventStream,
        bytes: &[u8],
    ) -> io::Result<()> {
        let (path, label) = match stream {
            LaunchLogEventStream::Stdout => (self.files.stdout.clone(), "stdout"),
            LaunchLogEventStream::Stderr => (self.files.stderr.clone(), "stderr"),
        };
        self.write(&path, bytes)?;
        if let Some(combined) = self.files.combined.clone() {
            let mut block = format!("[{label}]\n").into_bytes();
            block.extend_from_slice(bytes);
            if bytes.last() != Some(&b'\n') {
                block.push(b'\n');
            }
            self.write(&combined, &block)?;
        }
        Ok(())
    }

    pub(crate) fn append_events(
        &mut self,
        events: &[LaunchLogEvent],
        indexes: &Indexes,
    ) -> io::Result<()> {
        if events.is_empty() {
            return Ok(());
        }
        let mut block = Vec::new();
        let mut entries = Vec::with_capacity(events.len());
        for event in events {
            entries.push(IndexEntry {
                seq: event.seq,
                start: block.len() as u64,
            });
            block.extend_from_slice(nerve_compat::json::stringify(event)?.as_bytes());
            block.push(b'\n');
        }
        let path = self.files.events.clone();
        let start = self.write(&path, &block)?;
        for entry in &mut entries {
            entry.start += start;
        }
        // When the index is behind (not built for this file yet) the next query scans.
        let index = indexes.ensure(&path);
        let mut index = index.lock().unwrap_or_else(PoisonError::into_inner);
        index.append(start, &entries, start + block.len() as u64, false);
        Ok(())
    }

    /// Syncs every open file and releases the handles.
    pub(crate) fn close(&mut self) {
        for (path, open) in self.open.drain() {
            if let Err(error) = open.file.sync_all() {
                tracing::warn!("could not sync {}: {error}", path.display());
            }
        }
    }

    /// Appends and returns the offset the bytes start at.
    fn write(&mut self, path: &Path, bytes: &[u8]) -> io::Result<u64> {
        if !self.open.contains_key(path) {
            let file = open_append(path)?;
            let size = file.metadata()?.len();
            self.open.insert(path.to_owned(), OpenFile { file, size });
        }
        let Some(open) = self.open.get_mut(path) else {
            return Err(io::Error::other("log file is not open"));
        };
        let start = open.size;
        if let Err(error) = open.file.write_all(bytes) {
            // Offsets are unknown after a failed write; reopen on the next append.
            self.open.remove(path);
            return Err(error);
        }
        open.size += bytes.len() as u64;
        Ok(start)
    }
}

fn open_append(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        let mut builder = DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(parent)?;
    }
    let mut options = OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
