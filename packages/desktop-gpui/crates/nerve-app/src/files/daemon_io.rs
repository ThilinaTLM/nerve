//! Daemon-backed byte sources for the previews: a [`ResourceLoader`] for the
//! images of a rendered Markdown file and a [`RangeSource`] for audio and
//! video. Both read `/api/filesystem/media` through `nerve-client`, which
//! holds the token, so nothing here sees it and a remote daemon works the
//! same. They block: the loader runs on the background executor and the
//! source is read from the media views' own threads.

use std::io;
use std::sync::Arc;

use gpui::{App, AppContext as _, Task};
use nerve_client::{ByteRange, DaemonTarget};

use super::previews::ResourceLoader;
use crate::media::source::RangeSource;

pub struct DaemonLoader {
    pub target: DaemonTarget,
    pub project_id: String,
}

impl ResourceLoader for DaemonLoader {
    fn load(&self, path: &str, cx: &mut App) -> Task<anyhow::Result<Arc<[u8]>>> {
        let (target, project, path) = (
            self.target.clone(),
            self.project_id.clone(),
            path.to_string(),
        );
        cx.background_spawn(async move {
            let reply =
                nerve_client::media(&target, &project, &path, &Default::default(), |_, _| {})?;
            Ok(Arc::from(reply.bytes))
        })
    }
}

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
