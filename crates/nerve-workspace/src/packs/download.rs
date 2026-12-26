//! One resumable HTTP download.

use std::io;
use std::path::Path;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

const STALLED: &str = "Download stalled: no data received.";

#[derive(Debug)]
pub(super) enum DownloadError {
    Cancelled,
    /// The server answered with an error status; retrying will not help.
    Http(u16),
    /// A local failure retrying cannot fix.
    Local(&'static str),
    /// A dropped connection or a stall: resume.
    Interrupted(String),
}

/// A local failure (disk full, no permission) has a message of its own.
pub(super) fn local_error(error: &io::Error) -> DownloadError {
    match error.kind() {
        io::ErrorKind::StorageFull => DownloadError::Local(
            "Not enough disk space to download this pack. Free some space and try again.",
        ),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            DownloadError::Local(
                "Nerve cannot write to its packs folder. Check the folder's permissions and try again.",
            )
        }
        _ => DownloadError::Interrupted(error.to_string()),
    }
}

pub(super) async fn file_size(path: &Path) -> u64 {
    tokio::fs::metadata(path)
        .await
        .map_or(0, |metadata| metadata.len())
}

/// Appends to `path` from where it ends. `received` gets every new byte count,
/// starting with what was on disk.
pub(super) async fn download(
    url: &str,
    size: u64,
    path: &Path,
    stall: Duration,
    cancel: &CancellationToken,
    received: &(dyn Fn(u64) + Send + Sync),
) -> Result<(), DownloadError> {
    let mut offset = file_size(path).await;
    if offset > size {
        let _ = tokio::fs::remove_file(path).await;
        offset = 0;
    }
    if offset == size {
        received(offset);
        return Ok(());
    }
    let client =
        nerve_net::client().map_err(|error| DownloadError::Interrupted(error.to_string()))?;
    let mut request = client.get(url);
    if offset > 0 {
        request = request.header("range", format!("bytes={offset}-"));
    }
    let mut response = guarded(request.send(), stall, cancel).await?;
    let status = response.status();
    let append = status.as_u16() == 206 && offset > 0;
    if status.as_u16() == 416 && offset > 0 {
        let _ = tokio::fs::remove_file(path).await;
        return Box::pin(download(url, size, path, stall, cancel, received)).await;
    }
    if !append && !status.is_success() {
        return Err(DownloadError::Http(status.as_u16()));
    }
    if append {
        received(offset);
    }
    let mut options = tokio::fs::OpenOptions::new();
    options.create(true);
    if append {
        options.append(true);
    } else {
        options.write(true).truncate(true);
    }
    let mut file = options.open(path).await.map_err(|e| local_error(&e))?;
    let outcome = loop {
        match guarded(response.chunk(), stall, cancel).await {
            Ok(Some(chunk)) => {
                received(chunk.len() as u64);
                if let Err(error) = file.write_all(&chunk).await {
                    break Err(local_error(&error));
                }
            }
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    // What arrived is kept for the next attempt.
    let flushed = file.flush().await.map_err(|e| local_error(&e));
    outcome.and(flushed)
}

async fn guarded<T>(
    work: impl Future<Output = reqwest::Result<T>>,
    stall: Duration,
    cancel: &CancellationToken,
) -> Result<T, DownloadError> {
    tokio::select! {
        () = cancel.cancelled() => Err(DownloadError::Cancelled),
        result = tokio::time::timeout(stall, work) => match result {
            Err(_) => Err(DownloadError::Interrupted(STALLED.to_owned())),
            Ok(result) => result.map_err(|error| {
                tracing::debug!(%error, "pack download request failed");
                // What the old server reports for any failed request.
                DownloadError::Interrupted("fetch failed".to_owned())
            }),
        },
    }
}
