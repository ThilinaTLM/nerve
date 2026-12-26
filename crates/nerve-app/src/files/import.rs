//! Uploading files from outside the project into it (OS drops and pastes of
//! files copied in a file manager). The files are read on this machine and
//! written by the daemon (`POST /api/filesystem/project/upload`), because the
//! daemon may run elsewhere: the client never writes project paths itself.
//! Reads the files on the awaiting thread: await it from a background task.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::paths::duplicate_name;
use nerve_client::{
    DaemonTarget, HttpError, PROJECT_UPLOAD_MAX_FILE_BYTES, PROJECT_UPLOAD_MAX_FILES,
    PROJECT_UPLOAD_MAX_TOTAL_BYTES, ProjectUploadFile, upload_project_files,
};

const MIB: u64 = 1024 * 1024;

/// A local file to upload, named relative to the destination folder.
#[derive(Debug, PartialEq)]
struct Planned {
    name: String,
    path: PathBuf,
}

/// The name each source gets in the destination: its own, or `name copy`
/// (the scheme of in-tree paste and duplicate) when `taken` already holds it
/// or an earlier source claimed it.
fn unique_names(sources: &[PathBuf], taken: &HashSet<String>) -> Result<Vec<String>, String> {
    let mut taken = taken.clone();
    let mut names = Vec::with_capacity(sources.len());
    for source in sources {
        let name = source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("{} has no usable name.", source.display()))?;
        let is_dir = fs::metadata(source).is_ok_and(|m| m.is_dir());
        let unique = if taken.contains(name) {
            duplicate_name(name, is_dir, &taken)
        } else {
            name.to_string()
        };
        taken.insert(unique.clone());
        names.push(unique);
    }
    Ok(names)
}

/// What to do about names the destination already has.
pub enum Existing {
    /// Upload under `name copy`; holds the names now in the folder (a paste).
    Rename(HashSet<String>),
    /// Upload nothing and report [`ImportError::Exists`] (a drop).
    Keep,
    /// Overwrite the files the user agreed to replace.
    Replace,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ImportError {
    /// Nothing was uploaded; the server's list of what is in the way.
    Exists(String),
    Failed(String),
}

impl From<String> for ImportError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

/// Uploads `sources` (files, and folders with their structure) into the
/// project folder `directory` and returns the project-relative paths written.
/// Fails before sending anything when the web's limits (500 files, 50 MiB per file, 128 MiB in total) are exceeded.
pub async fn import(
    daemon: &DaemonTarget,
    project_id: &str,
    directory: &str,
    sources: &[PathBuf],
    existing: &Existing,
) -> Result<Vec<String>, ImportError> {
    let none = HashSet::new();
    let taken = match existing {
        Existing::Rename(taken) => taken,
        Existing::Keep | Existing::Replace => &none,
    };
    let names = unique_names(sources, taken)?;
    let planned = plan(sources, &names)?;
    let mut files = Vec::with_capacity(planned.len());
    for file in planned {
        let data = fs::read(&file.path)
            .map_err(|e| format!("Could not read {}: {e}", file.path.display()))?;
        files.push(ProjectUploadFile {
            name: file.name,
            data,
        });
    }
    let overwrite = matches!(existing, Existing::Replace);
    upload_project_files(daemon, project_id, directory, &files, overwrite)
        .await
        .map_err(|e| {
            let message = format!("{e:#}");
            match e.downcast_ref::<HttpError>() {
                Some(http) if http.code.as_deref() == Some("PROJECT_ENTRY_EXISTS") => {
                    ImportError::Exists(message)
                }
                _ => ImportError::Failed(message),
            }
        })
}

/// Walks `sources` (named `names` in the destination) and checks the upload limits. Symlinks inside folders are
/// skipped, so an upload never leaves the dropped tree; empty folders carry
/// no files and are not recreated.
fn plan(sources: &[PathBuf], names: &[String]) -> Result<Vec<Planned>, String> {
    let mut files = Vec::new();
    let mut total = 0u64;
    for (source, name) in sources.iter().zip(names) {
        walk(source, name, &mut files, &mut total)?;
    }
    if files.is_empty() {
        return Err("There are no files to upload (empty folders are skipped).".to_string());
    }
    Ok(files)
}

fn walk(path: &Path, name: &str, files: &mut Vec<Planned>, total: &mut u64) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("Could not read {name}: {e}"))?;
    if meta.is_dir() {
        let entries =
            fs::read_dir(path).map_err(|e| format!("Could not read folder {name}: {e}"))?;
        let mut children = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| format!("Could not read folder {name}: {e}"))?;
            let file_type = entry
                .file_type()
                .map_err(|e| format!("Could not read {name}: {e}"))?;
            if file_type.is_symlink() {
                continue;
            }
            let Some(child) = entry.file_name().to_str().map(str::to_string) else {
                return Err(format!("A name in {name} is not valid text."));
            };
            children.push((child, entry.path()));
        }
        children.sort();
        for (child, child_path) in children {
            walk(&child_path, &format!("{name}/{child}"), files, total)?;
        }
        return Ok(());
    }
    if !meta.is_file() {
        return Ok(());
    }
    if meta.len() > PROJECT_UPLOAD_MAX_FILE_BYTES {
        return Err(format!(
            "{name} is larger than the {} MiB per-file upload limit.",
            PROJECT_UPLOAD_MAX_FILE_BYTES / MIB
        ));
    }
    if files.len() >= PROJECT_UPLOAD_MAX_FILES {
        return Err(format!(
            "At most {PROJECT_UPLOAD_MAX_FILES} files can be uploaded at once."
        ));
    }
    *total += meta.len();
    if *total > PROJECT_UPLOAD_MAX_TOTAL_BYTES {
        return Err(format!(
            "Uploads are limited to {} MiB in total.",
            PROJECT_UPLOAD_MAX_TOTAL_BYTES / MIB
        ));
    }
    files.push(Planned {
        name: name.to_string(),
        path: path.to_path_buf(),
    });
    Ok(())
}

#[cfg(test)]
#[path = "tests/import.rs"]
mod tests;
