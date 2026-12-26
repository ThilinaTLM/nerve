//! JSON documents and JSON lines, written as `JSON.stringify` writes them.

use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Durability, WriteOptions, atomic_write, queue};

const TAIL_CHUNK_BYTES: u64 = 64 * 1024;

/// Two-space indented with a final newline, fsynced before the rename.
pub fn atomic_write_json<T: Serialize + ?Sized>(
    path: &Path,
    value: &T,
    mode: Option<u32>,
) -> impl Future<Output = io::Result<()>> + Send + 'static + use<T> {
    let text = nerve_compat::json::stringify_pretty(value).map_err(io::Error::from);
    let written = text.map(|mut text| {
        text.push('\n');
        let options = WriteOptions {
            mode,
            durability: Durability::File,
        };
        atomic_write(path, text.into_bytes(), options)
    });
    async move { written?.await.map(drop) }
}

/// Reads and decodes a document. A missing file is `None`; any other failure is an error.
/// Invalid UTF-8 reads as U+FFFD and a BOM makes the document invalid, as in Node.
pub async fn read_json<T: DeserializeOwned + Send + 'static>(
    path: impl AsRef<Path>,
) -> io::Result<Option<T>> {
    let path = path.as_ref().to_path_buf();
    blocking(move || {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        decode(&nerve_compat::text::decode_utf8(&bytes)).map(Some)
    })
    .await
}

fn decode<T: DeserializeOwned>(text: &str) -> io::Result<T> {
    let value = nerve_compat::json::parse(text)?;
    Ok(serde_json::from_value(value)?)
}

/// The whole file, read after the queued mutations of it.
pub fn read_text_consistent(
    path: &Path,
) -> impl Future<Output = io::Result<String>> + Send + 'static + use<> {
    queue::spawn_blocking_in_turn(path, |resolved| {
        let bytes = std::fs::read(resolved)?;
        Ok(nerve_compat::text::decode_utf8(&bytes).into_owned())
    })
}

/// Appends one batch in one write and fsyncs it, queued with the other mutations of the
/// file, so batches stay contiguous. An empty batch creates nothing.
pub fn append_json_lines<T: Serialize>(
    path: &Path,
    values: &[T],
    mode: Option<u32>,
) -> impl Future<Output = io::Result<()>> + Send + 'static + use<T> {
    let contents = lines(values);
    let empty = values.is_empty();
    let written = (!empty).then(|| {
        queue::spawn_blocking_in_turn(path, move |resolved| {
            let contents = contents?;
            if let Some(parent) = resolved.parent() {
                super::create_directories(parent, None)?;
            }
            let mut options = OpenOptions::new();
            options.append(true).create(true);
            super::set_open_mode(&mut options, mode);
            let mut file = options.open(resolved)?;
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
            if let Some(mode) = mode {
                let _ = super::set_mode(resolved, mode);
            }
            Ok(())
        })
    });
    async move {
        match written {
            Some(written) => written.await,
            None => Ok(()),
        }
    }
}

/// Replaces the file with these lines, atomically.
pub fn rewrite_json_lines<T: Serialize>(
    path: &Path,
    values: &[T],
    mode: Option<u32>,
) -> impl Future<Output = io::Result<()>> + Send + 'static + use<T> {
    let written = lines(values).map(|contents| {
        let options = WriteOptions {
            mode,
            durability: Durability::File,
        };
        atomic_write(path, contents.into_bytes(), options)
    });
    async move { written?.await.map(drop) }
}

fn lines<T: Serialize>(values: &[T]) -> io::Result<String> {
    let mut contents = String::new();
    for value in values {
        contents.push_str(&nerve_compat::json::stringify(value)?);
        contents.push('\n');
    }
    Ok(contents)
}

/// One line, trimmed as JavaScript trims. A bad line is skipped with a warning, so it
/// cannot lose a log.
fn line<T: DeserializeOwned>(path: &Path, number: Option<usize>, bytes: &[u8]) -> Option<T> {
    let text = nerve_compat::text::decode_utf8(bytes);
    let text = nerve_compat::text::trim(&text);
    if text.is_empty() {
        return None;
    }
    match decode(text) {
        Ok(value) => Some(value),
        Err(error) => {
            match number {
                Some(number) => tracing::warn!(
                    "Skipping invalid JSONL line {}:{number}: {error}",
                    path.display()
                ),
                None => tracing::warn!(
                    "Skipping invalid JSONL line in tail of {}: {error}",
                    path.display()
                ),
            }
            None
        }
    }
}

/// Every valid line in file order. A missing file has none.
pub async fn read_json_lines<T: DeserializeOwned + Send + 'static>(
    path: impl AsRef<Path>,
) -> io::Result<Vec<T>> {
    let path = path.as_ref().to_path_buf();
    blocking(move || {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        Ok(bytes
            .split(|byte| *byte == b'\n')
            .enumerate()
            .filter_map(|(index, bytes)| line(&path, Some(index + 1), bytes))
            .collect())
    })
    .await
}

/// The last `limit` valid lines in file order, reading only the end of the file.
pub async fn read_json_lines_tail<T: DeserializeOwned + Send + 'static>(
    path: impl AsRef<Path>,
    limit: usize,
) -> io::Result<Vec<T>> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let path = path.as_ref().to_path_buf();
    blocking(move || {
        let mut newest_first = Vec::new();
        visit_reverse(&path, None, |value| {
            newest_first.push(value);
            newest_first.len() < limit
        })?;
        newest_first.reverse();
        Ok(newest_first)
    })
    .await
}

/// Visits valid lines newest first until `visit` returns false. `end_offset` starts at a line
/// boundary before the end and ignores what was written after it.
pub async fn visit_json_lines_reverse<T: DeserializeOwned + 'static>(
    path: impl AsRef<Path>,
    end_offset: Option<u64>,
    visit: impl FnMut(T) -> bool + Send + 'static,
) -> io::Result<()> {
    let path = path.as_ref().to_path_buf();
    blocking(move || visit_reverse(&path, end_offset, visit)).await
}

fn visit_reverse<T: DeserializeOwned>(
    path: &Path,
    end_offset: Option<u64>,
    mut visit: impl FnMut(T) -> bool,
) -> io::Result<()> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let size = file.metadata()?.len();
    let mut position = size.min(end_offset.unwrap_or(u64::MAX));
    // The start of a line that began before the chunk. Splitting bytes keeps UTF-8 whole.
    let mut fragment = Vec::new();
    while position > 0 {
        let length = TAIL_CHUNK_BYTES.min(position);
        position -= length;
        let mut combined = Vec::with_capacity(length as usize + fragment.len());
        file.seek(SeekFrom::Start(position))?;
        (&mut file).take(length).read_to_end(&mut combined)?;
        combined.append(&mut fragment);
        let mut parts: Vec<&[u8]> = combined.split(|byte| *byte == b'\n').collect();
        for bytes in parts.drain(1..).rev() {
            if let Some(value) = line(path, None, bytes)
                && !visit(value)
            {
                return Ok(());
            }
        }
        fragment = parts.first().map(|part| part.to_vec()).unwrap_or_default();
    }
    if let Some(value) = line(path, None, &fragment) {
        visit(value);
    }
    Ok(())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(io::Error::other)?
}
