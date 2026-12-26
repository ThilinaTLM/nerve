//! Sparse seq → byte offset index over the append-only events file of a launch.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// One checkpoint every this many events keeps a seek at most this many lines.
pub(crate) const LOG_INDEX_STRIDE: u64 = 256;
const READ_CHUNK_BYTES: usize = 64 * 1024;
const MAX_CACHED_INDEXES: usize = 64;

/// One event line: its seq and the offsets of the line including its newline.
#[derive(Clone, Copy)]
pub(crate) struct IndexEntry {
    pub seq: u64,
    pub start: u64,
}

/// A consistent prefix of the file at one instant.
#[derive(Clone, Default)]
pub(crate) struct Snapshot {
    /// Bytes of the file covered by complete lines.
    pub bytes: u64,
    pub count: u64,
    pub last_seq: u64,
    pub reconstructed: bool,
    /// `(seq, offset)` of event ordinal `i * LOG_INDEX_STRIDE`.
    pub checkpoints: Vec<(u64, u64)>,
}

impl Snapshot {
    /// Extends an index that covers exactly `from` bytes. Ignored when it is elsewhere.
    pub(crate) fn append(
        &mut self,
        from: u64,
        entries: &[IndexEntry],
        to: u64,
        reconstructed: bool,
    ) {
        if from != self.bytes {
            return;
        }
        for entry in entries {
            if self.count.is_multiple_of(LOG_INDEX_STRIDE) {
                self.checkpoints.push((entry.seq, entry.start));
            }
            self.count += 1;
            self.last_seq = entry.seq;
        }
        self.bytes = to;
        self.reconstructed |= reconstructed;
    }

    /// Where a forward scan for events after (`seq`) or from (`inclusive`) a seq starts:
    /// the offset and the ordinal of the event there.
    pub(crate) fn seek(&self, seq: u64, inclusive: bool) -> (u64, u64) {
        let found =
            self.checkpoints.partition_point(
                |&(value, _)| {
                    if inclusive { value <= seq } else { value < seq }
                },
            );
        match found.checked_sub(1) {
            Some(at) => (self.checkpoints[at].1, at as u64 * LOG_INDEX_STRIDE),
            None => (0, 0),
        }
    }
}

pub(crate) fn line_seq(line: &[u8]) -> Option<u64> {
    let value = nerve_compat::json::parse(&nerve_compat::text::decode_utf8(line)).ok()?;
    let seq = value.get("seq")?.as_f64()?;
    (seq.fract() == 0.0 && seq >= 0.0).then_some(seq as u64)
}

fn open(path: &Path) -> io::Result<Option<File>> {
    match File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Visits the complete lines in `[from, to)` forwards: the line without its newline,
/// its start offset and the offset after it.
pub(crate) fn scan_lines(
    path: &Path,
    from: u64,
    to: u64,
    mut visit: impl FnMut(&[u8], u64, u64) -> ControlFlow<()>,
) -> io::Result<()> {
    if from >= to {
        return Ok(());
    }
    let Some(mut file) = open(path)? else {
        return Ok(());
    };
    file.seek(SeekFrom::Start(from))?;
    let mut reader = file.take(to - from);
    let mut chunk = vec![0; READ_CHUNK_BYTES];
    let mut carry: Vec<u8> = Vec::new();
    let mut line_start = from;
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            return Ok(());
        }
        let mut rest = &chunk[..read];
        while let Some(newline) = rest.iter().position(|&byte| byte == b'\n') {
            let line: &[u8] = if carry.is_empty() {
                &rest[..newline]
            } else {
                carry.extend_from_slice(&rest[..newline]);
                &carry
            };
            let end = line_start + line.len() as u64 + 1;
            let flow = visit(line, line_start, end);
            if flow.is_break() {
                return Ok(());
            }
            line_start = end;
            carry.clear();
            rest = &rest[newline + 1..];
        }
        carry.extend_from_slice(rest);
    }
}

/// Visits the lines before `end_offset` newest first.
pub(crate) fn scan_lines_reverse(
    path: &Path,
    end_offset: u64,
    mut visit: impl FnMut(&[u8]) -> ControlFlow<()>,
) -> io::Result<()> {
    let Some(mut file) = open(path)? else {
        return Ok(());
    };
    let mut position = file.metadata()?.len().min(end_offset);
    // The start of the line that the previous (later) chunk cut.
    let mut tail: Vec<u8> = Vec::new();
    while position > 0 {
        let length = position.min(READ_CHUNK_BYTES as u64);
        position -= length;
        let mut data = vec![0; length as usize];
        file.seek(SeekFrom::Start(position))?;
        file.read_exact(&mut data)?;
        data.extend_from_slice(&tail);
        let mut end = data.len();
        while let Some(newline) = data[..end].iter().rposition(|&byte| byte == b'\n') {
            let line = &data[newline + 1..end];
            if !line.is_empty() && visit(line).is_break() {
                return Ok(());
            }
            end = newline;
        }
        data.truncate(end);
        tail = data;
    }
    if !tail.is_empty() {
        let _ = visit(&tail);
    }
    Ok(())
}

pub(crate) type SharedIndex = Arc<Mutex<Snapshot>>;

/// Indexes of the events files, least recently used evicted.
#[derive(Default)]
pub(crate) struct Indexes(Mutex<Cache>);

#[derive(Default)]
struct Cache {
    clock: u64,
    /// With the clock value of the last use.
    indexes: HashMap<PathBuf, (u64, SharedIndex)>,
}

impl Indexes {
    /// The index of a file; empty for a new one.
    pub(crate) fn ensure(&self, path: &Path) -> SharedIndex {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Cache { clock, indexes } = &mut *guard;
        *clock += 1;
        let now = *clock;
        let entry = indexes.entry(path.to_owned()).or_default();
        entry.0 = now;
        let index = entry.1.clone();
        while indexes.len() > MAX_CACHED_INDEXES {
            let oldest = indexes
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(path, _)| path.clone());
            let Some(oldest) = oldest else { break };
            indexes.remove(&oldest);
        }
        index
    }

    pub(crate) fn forget(&self, path: &Path) {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard.indexes.remove(path);
    }

    /// The index after scanning what the file gained since it was last seen. A partial
    /// trailing line is not visible yet. Blocking.
    pub(crate) fn snapshot(&self, path: &Path) -> io::Result<Snapshot> {
        let shared = self.ensure(path);
        let mut index = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let size = match std::fs::metadata(path) {
            Ok(metadata) => metadata.len(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
            Err(error) => return Err(error),
        };
        if index.bytes < size {
            let from = index.bytes;
            let mut entries = Vec::new();
            let mut end = from;
            let mut reconstructed = false;
            scan_lines(path, from, size, |line, start, line_end| {
                end = line_end;
                if let Some(seq) = line_seq(line) {
                    entries.push(IndexEntry { seq, start });
                    reconstructed |= line
                        .windows(b"\"reconstructed\"".len())
                        .any(|window| window == b"\"reconstructed\"");
                }
                ControlFlow::Continue(())
            })?;
            index.append(from, &entries, end, reconstructed);
        }
        Ok(index.clone())
    }
}
