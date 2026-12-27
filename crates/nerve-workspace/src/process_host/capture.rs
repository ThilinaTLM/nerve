use nerve_process::process::{OutputChunk, OutputStream};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

use super::Progress;

pub const PROCESS_OUTPUT_LIMIT_BYTES: usize = 16 * 1024 * 1024;
pub const PROCESS_DIAGNOSTIC_RESERVE_BYTES: usize = 16 * 1024;
const TRUNCATION_NOTICE: &[u8] = b"\n[Nerve: process output truncated at capture limit]\n";

/// Writes both streams to one file, bounded, leaving room for the notices.
pub(super) struct Capture {
    file: tokio::fs::File,
    written: usize,
    child_limit: usize,
    truncated: bool,
    on_progress: Option<Progress>,
}

impl Capture {
    pub(super) fn new(
        file: tokio::fs::File,
        may_diagnose: bool,
        on_progress: Option<Progress>,
    ) -> Self {
        let reserve = if may_diagnose {
            PROCESS_DIAGNOSTIC_RESERVE_BYTES
        } else {
            0
        };
        Self {
            file,
            written: 0,
            child_limit: PROCESS_OUTPUT_LIMIT_BYTES - TRUNCATION_NOTICE.len() - reserve,
            truncated: false,
            on_progress,
        }
    }

    /// Stops reading on a write error; the process host keeps draining the process.
    pub(super) async fn drain(
        &mut self,
        mut output: mpsc::Receiver<OutputChunk>,
    ) -> std::io::Result<()> {
        while let Some(chunk) = output.recv().await {
            if self.written + chunk.data.len() > self.child_limit {
                self.truncated = true;
            }
            self.append(chunk.stream, &chunk.data, self.child_limit)
                .await?;
        }
        Ok(())
    }

    async fn append(
        &mut self,
        stream: OutputStream,
        data: &[u8],
        limit: usize,
    ) -> std::io::Result<()> {
        let bounded = &data[..data.len().min(limit.saturating_sub(self.written))];
        if bounded.is_empty() {
            return Ok(());
        }
        self.written += bounded.len();
        self.file.write_all(bounded).await?;
        // Readiness and tool results read the file while the command runs.
        self.file.flush().await?;
        if let Some(progress) = &self.on_progress {
            progress(stream, String::from_utf8_lossy(bounded).into_owned());
        }
        Ok(())
    }

    pub(super) async fn finish(mut self, diagnostic: Option<String>) -> std::io::Result<()> {
        if self.truncated {
            self.append(
                OutputStream::Stderr,
                TRUNCATION_NOTICE,
                PROCESS_OUTPUT_LIMIT_BYTES,
            )
            .await?;
        }
        if let Some(text) = diagnostic {
            self.append(
                OutputStream::Stderr,
                text.as_bytes(),
                PROCESS_OUTPUT_LIMIT_BYTES,
            )
            .await?;
        }
        self.file.flush().await
    }
}
