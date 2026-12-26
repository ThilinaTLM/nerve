//! Project media with HTTP range support.

use std::path::PathBuf;

use tokio::io::{AsyncReadExt, AsyncSeekExt, Take};

use super::content::modified_ms;
use super::{media_mime_type, native_path, resolve};
use crate::ServiceError;

#[derive(Debug, PartialEq, Eq)]
pub enum RangeRequest {
    /// No range header, or one that is ignored.
    Full,
    Unsatisfiable,
    Bytes {
        start: u64,
        end: u64,
    },
}

/// A single `bytes=` range against a file size.
pub fn parse_byte_range(header: Option<&str>, size: u64) -> RangeRequest {
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let number = |text: &str| text.parse::<u64>().unwrap_or(u64::MAX);
    let Some((first, last)) = header
        .map(nerve_compat::text::trim)
        .and_then(|header| header.strip_prefix("bytes="))
        .and_then(|range| range.split_once('-'))
        .filter(|(first, last)| digits(first) && digits(last))
    else {
        return RangeRequest::Full;
    };
    if first.is_empty() {
        if last.is_empty() {
            return RangeRequest::Full;
        }
        let suffix = number(last);
        if suffix == 0 || size == 0 {
            return RangeRequest::Unsatisfiable;
        }
        return RangeRequest::Bytes {
            start: size.saturating_sub(suffix),
            end: size - 1,
        };
    }
    let start = number(first);
    let end = (!last.is_empty()).then(|| number(last));
    if end.is_some_and(|end| end < start) {
        return RangeRequest::Full;
    }
    if start >= size {
        return RangeRequest::Unsatisfiable;
    }
    RangeRequest::Bytes {
        start,
        end: end.unwrap_or(u64::MAX).min(size - 1),
    }
}

/// The part of a file a response streams.
#[derive(Debug)]
pub struct MediaBody {
    pub path: PathBuf,
    pub start: u64,
    pub length: u64,
}

impl MediaBody {
    pub async fn open(&self) -> std::io::Result<Take<tokio::fs::File>> {
        let mut file = tokio::fs::File::open(&self.path).await?;
        file.seek(std::io::SeekFrom::Start(self.start)).await?;
        Ok(file.take(self.length))
    }
}

#[derive(Debug)]
pub struct MediaResponse {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<MediaBody>,
}

fn not_found() -> ServiceError {
    ServiceError::new(404, "MEDIA_NOT_FOUND", "Media file not found.")
}

/// `GET /filesystem/media`.
pub async fn media_response(
    directory: PathBuf,
    path: &str,
    range: Option<&str>,
    if_none_match: Option<&str>,
) -> Result<MediaResponse, ServiceError> {
    let target = native_path(&resolve(&directory, ""), path);
    let mime = media_mime_type(&target.to_string_lossy()).ok_or_else(not_found)?;
    let info = tokio::fs::metadata(&target)
        .await
        .ok()
        .filter(|info| info.is_file())
        .ok_or_else(not_found)?;
    let size = info.len();
    let etag = format!("W/\"{size:x}-{:x}\"", modified_ms(&info).trunc() as i64);
    let mut headers = vec![
        ("content-type", mime.to_string()),
        ("accept-ranges", "bytes".to_string()),
        ("x-content-type-options", "nosniff".to_string()),
        ("content-disposition", "inline".to_string()),
        ("etag", etag.clone()),
        ("cache-control", "private, no-cache".to_string()),
    ];
    let unchanged = if_none_match.is_some_and(|tags| {
        tags.split(',')
            .map(nerve_compat::text::trim)
            .any(|tag| tag == etag || tag == "*")
    });
    if unchanged {
        return Ok(MediaResponse {
            status: 304,
            headers,
            body: None,
        });
    }
    let (status, start, length) = match parse_byte_range(range, size) {
        RangeRequest::Unsatisfiable => {
            headers.push(("content-range", format!("bytes */{size}")));
            return Ok(MediaResponse {
                status: 416,
                headers,
                body: None,
            });
        }
        RangeRequest::Full => (200, 0, size),
        RangeRequest::Bytes { start, end } => {
            headers.push(("content-range", format!("bytes {start}-{end}/{size}")));
            (206, start, end - start + 1)
        }
    };
    headers.push(("content-length", length.to_string()));
    Ok(MediaResponse {
        status: if length == 0 { 200 } else { status },
        headers,
        body: (length > 0).then_some(MediaBody {
            path: target,
            start,
            length,
        }),
    })
}

#[cfg(test)]
#[path = "tests/media.rs"]
mod tests;
