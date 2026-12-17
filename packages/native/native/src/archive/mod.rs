//! Extracts exactly one named regular file from a `.tgz` or `.zip`.
//! Nothing from the archive is used as a destination path, links are never followed,
//! and the result is written to a temporary sibling and renamed into place.
pub(crate) mod napi;

pub(crate) const CANCELLED: &str = "cancelled";

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Tgz,
    Zip,
}

impl Format {
    pub(crate) fn parse(name: &str) -> Result<Self, String> {
        match name {
            "tgz" => Ok(Self::Tgz),
            "zip" => Ok(Self::Zip),
            other => Err(format!("Unsupported archive format: {other}")),
        }
    }
}

pub(crate) struct Request<'a> {
    pub archive: &'a Path,
    pub format: Format,
    pub entry: &'a str,
    pub destination: &'a Path,
    pub max_bytes: u64,
}

pub(crate) fn extract_entry(request: &Request, cancelled: &AtomicBool) -> Result<u64, String> {
    if !request.destination.is_absolute() || request.destination.file_name().is_none() {
        return Err("The destination must be an absolute file path".into());
    }
    if request.entry.is_empty() {
        return Err("The archive entry name is empty".into());
    }
    let directory = request
        .destination
        .parent()
        .ok_or("The destination has no parent folder")?;
    fs::create_dir_all(directory).map_err(|e| format!("Cannot create destination folder: {e}"))?;
    let temporary = temporary_path(request.destination);
    // Failing here means the name is taken: the file is not ours, so it is left alone.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|e| format!("Cannot create temporary file: {e}"))?;
    let result = (|| {
        let bytes = match request.format {
            Format::Tgz => from_tgz(request, &mut file, cancelled)?,
            Format::Zip => from_zip(request, &mut file, cancelled)?,
        };
        file.flush().map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        Ok(bytes)
    })()
    .and_then(|bytes| {
        drop(file);
        fs::rename(&temporary, request.destination)
            .map_err(|e| format!("Cannot move extracted file into place: {e}"))?;
        Ok(bytes)
    });
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn temporary_path(destination: &Path) -> PathBuf {
    let name = destination
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    destination.with_file_name(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

fn from_tgz(request: &Request, out: &mut File, cancelled: &AtomicBool) -> Result<u64, String> {
    let file = File::open(request.archive).map_err(|e| format!("Cannot open archive: {e}"))?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let entries = archive
        .entries()
        .map_err(|e| format!("Cannot read archive: {e}"))?;
    for entry in entries {
        if cancelled.load(Ordering::Acquire) {
            return Err(CANCELLED.to_string());
        }
        let mut entry = entry.map_err(|e| format!("Cannot read archive: {e}"))?;
        let path = entry
            .path()
            .map_err(|e| format!("Cannot read archive: {e}"))?;
        let path = path.to_string_lossy();
        let name = path.strip_prefix("./").unwrap_or(&path);
        if name != request.entry {
            continue;
        }
        if !entry.header().entry_type().is_file() {
            return Err(format!("{} is not a regular file", request.entry));
        }
        let size = entry.header().size().map_err(|e| e.to_string())?;
        return copy_limited(&mut entry, size, out, request.max_bytes, cancelled);
    }
    Err(format!("{} was not found in the archive", request.entry))
}

fn from_zip(request: &Request, out: &mut File, cancelled: &AtomicBool) -> Result<u64, String> {
    let file = File::open(request.archive).map_err(|e| format!("Cannot open archive: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Cannot read archive: {e}"))?;
    let mut entry = archive
        .by_name(request.entry)
        .map_err(|_| format!("{} was not found in the archive", request.entry))?;
    let mode = entry.unix_mode().unwrap_or(0o100644);
    if entry.is_dir() || entry.is_symlink() || mode & 0o170000 != 0o100000 {
        return Err(format!("{} is not a regular file", request.entry));
    }
    let size = entry.size();
    copy_limited(&mut entry, size, out, request.max_bytes, cancelled)
}

fn copy_limited(
    from: &mut impl Read,
    declared: u64,
    to: &mut File,
    max_bytes: u64,
    cancelled: &AtomicBool,
) -> Result<u64, String> {
    if declared > max_bytes {
        return Err(format!("The archive entry exceeds {max_bytes} bytes"));
    }
    let mut buffer = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(CANCELLED.to_string());
        }
        let n = from
            .read(&mut buffer)
            .map_err(|e| format!("Cannot read archive entry: {e}"))?;
        if n == 0 {
            return Ok(total);
        }
        total += n as u64;
        if total > max_bytes {
            return Err(format!("The archive entry exceeds {max_bytes} bytes"));
        }
        to.write_all(&buffer[..n])
            .map_err(|e| format!("Cannot write extracted file: {e}"))?;
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
