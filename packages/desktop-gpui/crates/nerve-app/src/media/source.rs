//! Where media bytes come from. Views and decoders read through a
//! [`RangeSource`], never from disk or the network themselves, so the same
//! code plays a file on the daemon's machine (the daemon-backed source reads
//! `/api/filesystem/media` with `Range`) and a local file in the dev preview.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Random access to one media file. Implementations block, so call them from
/// a background thread, never from the UI thread.
pub trait RangeSource: Send + Sync + 'static {
    /// Size of the file in bytes.
    fn len(&self) -> u64;

    /// The `Content-Type` the server reported, when known.
    fn content_type(&self) -> Option<String>;

    /// The bytes in `start..end`, clamped to the file. Short reads only at
    /// the end of the file.
    fn read_range(&self, start: u64, end: u64) -> io::Result<Vec<u8>>;
}

/// A file on this machine. Only for the dev preview: the app reads project
/// files through the daemon.
pub struct LocalFileSource {
    path: PathBuf,
    len: u64,
}

impl LocalFileSource {
    pub fn open(path: &Path) -> io::Result<Self> {
        let len = std::fs::metadata(path)?.len();
        Ok(Self {
            path: path.to_path_buf(),
            len,
        })
    }
}

impl RangeSource for LocalFileSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn content_type(&self) -> Option<String> {
        None
    }

    fn read_range(&self, start: u64, end: u64) -> io::Result<Vec<u8>> {
        let end = end.min(self.len);
        if start >= end {
            return Ok(Vec::new());
        }
        let mut file = std::fs::File::open(&self.path)?;
        file.seek(SeekFrom::Start(start))?;
        let mut buf = vec![0; (end - start) as usize];
        file.read_exact(&mut buf)?;
        Ok(buf)
    }
}

/// Size of one request to a source; reads near the last one hit its cache.
const WINDOW: u64 = 256 * 1024;

/// `Read + Seek` over a [`RangeSource`] with a one-window cache, for
/// demuxers that read in small steps.
pub struct RangeReader {
    source: Arc<dyn RangeSource>,
    pos: u64,
    window_start: u64,
    window: Vec<u8>,
}

impl RangeReader {
    pub fn new(source: Arc<dyn RangeSource>) -> Self {
        Self {
            source,
            pos: 0,
            window_start: 0,
            window: Vec::new(),
        }
    }
}

impl Read for RangeReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let len = self.source.len();
        if out.is_empty() || self.pos >= len {
            return Ok(0);
        }
        let in_window = self.pos >= self.window_start
            && self.pos < self.window_start + self.window.len() as u64;
        if !in_window {
            self.window = self.source.read_range(self.pos, self.pos + WINDOW)?;
            self.window_start = self.pos;
            if self.window.is_empty() {
                return Ok(0);
            }
        }
        let offset = (self.pos - self.window_start) as usize;
        let n = out.len().min(self.window.len() - offset);
        out[..n].copy_from_slice(&self.window[offset..offset + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for RangeReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let len = self.source.len() as i64;
        let next = match to {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(d) => len + d,
            SeekFrom::Current(d) => self.pos as i64 + d,
        };
        if next < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before the start",
            ));
        }
        self.pos = next as u64;
        Ok(self.pos)
    }
}

impl symphonia::core::io::MediaSource for RangeReader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.source.len())
    }
}
