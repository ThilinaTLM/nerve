//! The async entry point of archive extraction.

use std::path::PathBuf;

use tokio_util::sync::CancellationToken;

use super::{CANCELLED, Format, Request, extract_entry};
use crate::blocking;

#[derive(Clone, Debug)]
pub struct ExtractEntry {
    pub archive: PathBuf,
    pub format: Format,
    pub entry: String,
    pub destination: PathBuf,
    pub max_bytes: u64,
}

/// Extracts one named regular file into `destination` (temporary file, then
/// rename) and returns its size.
pub async fn extract(request: ExtractEntry, token: &CancellationToken) -> Result<u64, String> {
    if request.max_bytes == 0 {
        return Err("Invalid maxBytes".to_string());
    }
    blocking::run(
        token,
        "Archive extraction failed unexpectedly",
        move |cancelled| {
            extract_entry(
                &Request {
                    archive: &request.archive,
                    format: request.format,
                    entry: &request.entry,
                    destination: &request.destination,
                    max_bytes: request.max_bytes,
                },
                cancelled,
            )
        },
    )
    .await
    .map_err(|message| {
        if message == CANCELLED {
            "Extraction was cancelled".to_string()
        } else {
            message
        }
    })
}
