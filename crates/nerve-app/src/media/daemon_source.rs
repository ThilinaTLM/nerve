//! A project's audio or video file, read from the daemon.

use std::io;

use nerve_client::{ByteRange, DaemonTarget};

use super::source::RangeSource;

/// One media file on the daemon, read in ranges.
pub struct DaemonSource {
    target: DaemonTarget,
    project_id: String,
    path: String,
    len: u64,
    content_type: Option<String>,
}

impl DaemonSource {
    /// `len` is the file's size from the file route's reply.
    pub fn new(
        target: DaemonTarget,
        project_id: String,
        path: String,
        len: u64,
        content_type: Option<String>,
    ) -> Self {
        Self {
            target,
            project_id,
            path,
            len,
            content_type,
        }
    }
}

impl RangeSource for DaemonSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn content_type(&self) -> Option<String> {
        self.content_type.clone()
    }

    fn read_range(&self, start: u64, end: u64) -> io::Result<Vec<u8>> {
        let end = end.min(self.len);
        if start >= end {
            return Ok(Vec::new());
        }
        let range = ByteRange {
            start,
            end: Some(end - 1),
        };
        nerve_client::media_range(&self.target, &self.project_id, &self.path, range)
            .map(|reply| reply.bytes)
            .map_err(io::Error::other)
    }
}
