//! Creating, moving, copying, deleting, trashing and uploading project
//! entries. Ancestors may not be symbolic links; the entry itself is operated on
//! as a link and never followed.

use nerve_compat::path::RealPath as _;
use std::collections::HashSet;
use std::fs::Metadata;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use nerve_contracts::{FilesystemProjectEntriesCreateParams, FilesystemProjectEntry};
use serde_json::{Value, json};

use super::links::{copy_link, is_directory_link};
use super::listing::project_relative_directory;
use super::names::is_new_segment;
use super::{blocking, fs_failed, is_inside, resolve, shaped};
use crate::ServiceError;
use crate::desktop::trash::move_to_trash;

pub const UPLOAD_MAX_FILES: usize = 500;
pub const UPLOAD_MAX_FILE_BYTES: usize = 50 * 1024 * 1024;
pub const UPLOAD_MAX_TOTAL_BYTES: usize = 128 * 1024 * 1024;
/// The request body the upload route accepts.
pub const UPLOAD_BODY_LIMIT: usize = UPLOAD_MAX_TOTAL_BYTES + 1024 * 1024;

fn invalid(code: &str, message: impl Into<String>) -> ServiceError {
    ServiceError::new(400, code, message)
}

fn invalid_path(message: impl Into<String>) -> ServiceError {
    invalid("INVALID_PROJECT_PATH", message)
}

fn outside(message: &str) -> ServiceError {
    ServiceError::new(403, "FILE_PATH_OUTSIDE_PROJECT", message)
}

fn not_found(message: impl Into<String>) -> ServiceError {
    ServiceError::new(404, "PROJECT_ENTRY_NOT_FOUND", message)
}

fn exists(message: impl Into<String>) -> ServiceError {
    ServiceError::new(409, "PROJECT_ENTRY_EXISTS", message)
}

fn entry_path(raw: &str) -> Result<String, ServiceError> {
    let path = project_relative_directory(Some(raw)).map_err(|e| invalid_path(e.message))?;
    if path.is_empty() {
        return Err(invalid_path("The project root cannot be modified."));
    }
    Ok(path)
}

fn is_missing(error: &std::io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

fn link_info(path: &Path) -> Result<Option<Metadata>, ServiceError> {
    match std::fs::symlink_metadata(path) {
        Ok(info) => Ok(Some(info)),
        Err(error) if is_missing(&error) => Ok(None),
        Err(error) => Err(fs_failed("lstat", path)(error)),
    }
}

fn project_root(directory: &Path) -> Result<PathBuf, ServiceError> {
    let project = resolve(directory, "");
    project.realpath().map_err(fs_failed("realpath", &project))
}

fn resolve_entry(root: &Path, relative: &str) -> Result<PathBuf, ServiceError> {
    let absolute = resolve(root, relative);
    if !is_inside(root, &absolute) || absolute == root {
        return Err(outside("Path escapes the project root."));
    }
    let parent = resolve(&absolute, "..");
    let real = match parent.realpath() {
        Ok(real) => real,
        Err(error) if is_missing(&error) => {
            return Err(not_found("The parent folder does not exist."));
        }
        Err(error) => return Err(fs_failed("realpath", &parent)(error)),
    };
    if real != parent {
        return Err(outside("Project paths cannot traverse a symbolic link."));
    }
    Ok(absolute)
}

fn entry_of(name: &str, path: &str, kind: &str, symlink: bool) -> Value {
    json!({ "name": name, "path": path, "kind": kind, "symlink": symlink })
}

fn entry_for(absolute: &Path, path: &str) -> Result<FilesystemProjectEntry, ServiceError> {
    let info = std::fs::symlink_metadata(absolute).map_err(fs_failed("lstat", absolute))?;
    let link = info.file_type().is_symlink();
    let followed = if link {
        std::fs::metadata(absolute).ok()
    } else {
        Some(info)
    };
    let kind = match followed {
        Some(info) if info.is_dir() => "directory",
        Some(info) if info.is_file() => "file",
        _ => "other",
    };
    let name = path.rsplit('/').next().unwrap_or(path);
    shaped(entry_of(name, path, kind, link))
}

/// A new empty file or folder.
pub async fn create_entry(
    directory: PathBuf,
    request: FilesystemProjectEntriesCreateParams,
) -> Result<FilesystemProjectEntry, ServiceError> {
    let parent_path = project_relative_directory(request.parent_path.as_deref())?;
    let name = nerve_compat::text::trim(&request.name).to_string();
    if matches!(name.as_str(), "" | "." | "..") || name.contains(['\0', '/', '\\']) {
        return Err(ServiceError::internal(
            "Project entry name must be a single path segment.",
        ));
    }
    if !is_new_segment(&name, cfg!(windows)) {
        return Err(invalid_path(format!(
            "{name} is not a valid file name on Windows."
        )));
    }
    let file = serde_json::to_value(request.kind).is_ok_and(|kind| kind == "file");
    blocking(move || {
        let root = project_root(&directory)?;
        let parent = resolve(&root, &parent_path);
        if !is_inside(&root, &parent) {
            return Err(ServiceError::internal(
                "Project directory path escapes the project root.",
            ));
        }
        let real = parent.realpath().map_err(fs_failed("realpath", &parent))?;
        if !is_inside(&root, &real) || real != parent {
            return Err(ServiceError::internal(
                "Project entry parent cannot traverse a symbolic link.",
            ));
        }
        if !real.is_dir() {
            let shown = if parent_path.is_empty() {
                "."
            } else {
                &parent_path
            };
            return Err(ServiceError::internal(format!(
                "{shown} is not a directory."
            )));
        }
        let target = real.join(&name);
        if target.parent() != Some(real.as_path()) {
            return Err(outside("Path escapes the project root."));
        }
        if file {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .map_err(fs_failed("open", &target))?;
        } else {
            std::fs::create_dir(&target).map_err(fs_failed("mkdir", &target))?;
        }
        let path = match parent_path.as_str() {
            "" => name.clone(),
            parent => format!("{parent}/{name}"),
        };
        shaped(entry_of(
            &name,
            &path,
            if file { "file" } else { "directory" },
            false,
        ))
    })
    .await
}

struct Transfer {
    source: PathBuf,
    target: PathBuf,
    to: String,
}

fn prepare(directory: &Path, from: &str, to: &str) -> Result<Transfer, ServiceError> {
    let (from, to) = (entry_path(from)?, entry_path(to)?);
    let root = project_root(directory)?;
    let source = resolve_entry(&root, &from)?;
    let target = resolve_entry(&root, &to)?;
    if !to
        .split('/')
        .all(|part| is_new_segment(part, cfg!(windows)))
    {
        return Err(invalid_path(format!(
            "{to} is not a valid file name on Windows."
        )));
    }
    if link_info(&source)?.is_none() {
        return Err(not_found(format!("{from} does not exist.")));
    }
    if to == from || to.starts_with(&format!("{from}/")) {
        return Err(invalid(
            "PROJECT_ENTRY_INTO_SELF",
            "A folder cannot be moved or copied into itself.",
        ));
    }
    if link_info(&target)?.is_some() {
        return Err(exists(format!("{to} already exists.")));
    }
    let parent = resolve(&target, "..");
    if !std::fs::metadata(&parent)
        .map_err(fs_failed("stat", &parent))?
        .is_dir()
    {
        return Err(invalid_path("The destination parent is not a folder."));
    }
    Ok(Transfer { source, target, to })
}

pub async fn move_entry(
    directory: PathBuf,
    from: String,
    to: String,
) -> Result<FilesystemProjectEntry, ServiceError> {
    blocking(move || {
        let transfer = prepare(&directory, &from, &to)?;
        std::fs::rename(&transfer.source, &transfer.target)
            .map_err(fs_failed("rename", &transfer.source))?;
        entry_for(&transfer.target, &transfer.to)
    })
    .await
}

/// `cp` of a tree that keeps links as they are and never overwrites.
fn copy_tree(source: &Path, target: &Path) -> Result<(), ServiceError> {
    let info = std::fs::symlink_metadata(source).map_err(fs_failed("lstat", source))?;
    let kind = info.file_type();
    if kind.is_dir() {
        std::fs::create_dir(target).map_err(fs_failed("mkdir", target))?;
        for entry in std::fs::read_dir(source).map_err(fs_failed("scandir", source))? {
            let entry = entry.map_err(fs_failed("scandir", source))?;
            copy_tree(&entry.path(), &target.join(entry.file_name()))?;
        }
        // After the content, so that a read-only folder can still be filled.
        std::fs::set_permissions(target, info.permissions()).map_err(fs_failed("chmod", target))
    } else if kind.is_symlink() {
        copy_link(source, &info, target).map_err(fs_failed("symlink", target))
    } else if kind.is_file() {
        std::fs::copy(source, target)
            .map(|_| ())
            .map_err(fs_failed("copyfile", source))
    } else {
        Err(ServiceError::internal(format!(
            "Cannot copy a special file: {}",
            source.display()
        )))
    }
}

pub async fn copy_entry(
    directory: PathBuf,
    from: String,
    to: String,
) -> Result<FilesystemProjectEntry, ServiceError> {
    blocking(move || {
        let transfer = prepare(&directory, &from, &to)?;
        copy_tree(&transfer.source, &transfer.target)?;
        entry_for(&transfer.target, &transfer.to)
    })
    .await
}

/// Every path once, all resolved before anything is removed.
fn resolve_batch(
    directory: &Path,
    paths: &[String],
) -> Result<Vec<(String, PathBuf)>, ServiceError> {
    let root = project_root(directory)?;
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for raw in paths {
        let path = entry_path(raw)?;
        if seen.insert(path.clone()) {
            unique.push(path);
        }
    }
    unique
        .into_iter()
        .map(|path| {
            let absolute = resolve_entry(&root, &path)?;
            Ok((path, absolute))
        })
        .collect()
}

/// Removes for good. Returns what was there.
pub async fn delete_entries(
    directory: PathBuf,
    paths: Vec<String>,
) -> Result<Vec<String>, ServiceError> {
    blocking(move || {
        let mut deleted = Vec::new();
        for (path, absolute) in resolve_batch(&directory, &paths)? {
            let Some(info) = link_info(&absolute)? else {
                continue;
            };
            if info.is_dir() {
                std::fs::remove_dir_all(&absolute).map_err(fs_failed("rm", &absolute))?;
            } else if is_directory_link(&info) {
                std::fs::remove_dir(&absolute).map_err(fs_failed("rmdir", &absolute))?;
            } else {
                std::fs::remove_file(&absolute).map_err(fs_failed("unlink", &absolute))?;
            }
            deleted.push(path);
        }
        Ok(deleted)
    })
    .await
}

/// Moves into the operating system's trash. Returns what was there.
pub async fn trash_entries(
    directory: PathBuf,
    paths: Vec<String>,
) -> Result<Vec<String>, ServiceError> {
    let existing = blocking(move || {
        let mut existing = Vec::new();
        for (path, absolute) in resolve_batch(&directory, &paths)? {
            if link_info(&absolute)?.is_some() {
                existing.push((path, absolute));
            }
        }
        Ok(existing)
    })
    .await?;
    if !existing.is_empty() {
        let absolute: Vec<String> = existing
            .iter()
            .map(|(_, absolute)| absolute.to_string_lossy().into_owned())
            .collect();
        move_to_trash(&absolute).await?;
    }
    Ok(existing.into_iter().map(|(path, _)| path).collect())
}

/// One part of an upload; the name may hold `/` for folders.
#[derive(Clone, Debug)]
pub struct UploadFile {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Debug)]
pub struct Upload {
    pub project_id: String,
    pub path: String,
    pub overwrite: bool,
    pub files: Vec<UploadFile>,
}

fn upload_segments(raw: &str, windows: bool) -> Result<Vec<String>, ServiceError> {
    let name = raw.replace('\\', "/");
    if name.contains('\0')
        || name.starts_with('/')
        || name
            .split('/')
            .any(|segment| !is_new_segment(segment, windows))
    {
        let shown = if raw.is_empty() { "(empty)" } else { raw };
        return Err(invalid(
            "INVALID_UPLOAD_NAME",
            format!("Invalid file name: {shown}."),
        ));
    }
    Ok(name.split('/').map(str::to_string).collect())
}

fn check_limits(files: &[UploadFile]) -> Result<(), ServiceError> {
    let large = |message: String| ServiceError::new(413, "UPLOAD_TOO_LARGE", message);
    if files.is_empty() {
        return Err(invalid("INVALID_UPLOAD", "No files to upload."));
    }
    if files.len() > UPLOAD_MAX_FILES {
        return Err(large(format!(
            "At most {UPLOAD_MAX_FILES} files can be uploaded at once."
        )));
    }
    let mut total = 0;
    for file in files {
        if file.data.len() > UPLOAD_MAX_FILE_BYTES {
            return Err(large(format!(
                "{} exceeds the {} MiB per-file upload limit.",
                file.name,
                UPLOAD_MAX_FILE_BYTES / 1024 / 1024
            )));
        }
        total += file.data.len();
    }
    if total > UPLOAD_MAX_TOTAL_BYTES {
        return Err(large(format!(
            "Uploads are limited to {} MiB in total.",
            UPLOAD_MAX_TOTAL_BYTES / 1024 / 1024
        )));
    }
    Ok(())
}

/// Writes the files of an upload. Every target is checked before any is written.
pub async fn upload_files(
    directory: PathBuf,
    upload: Upload,
) -> Result<Vec<FilesystemProjectEntry>, ServiceError> {
    check_limits(&upload.files)?;
    let folder =
        project_relative_directory(Some(&upload.path)).map_err(|e| invalid_path(e.message))?;
    blocking(move || {
        let root = project_root(&directory)?;
        let base = resolve(&root, &folder);
        if !is_inside(&root, &base) {
            return Err(outside("Path escapes the project root."));
        }
        if base.realpath().map_err(fs_failed("realpath", &base))? != base {
            return Err(outside("Project paths cannot traverse a symbolic link."));
        }
        if !base.is_dir() {
            return Err(invalid_path("The upload destination is not a folder."));
        }
        let planned = upload
            .files
            .iter()
            .map(|file| Ok((file, upload_segments(&file.name, cfg!(windows))?)))
            .collect::<Result<Vec<_>, ServiceError>>()?;
        // Before anything is read or written: every file lands below the folder.
        for (_, segments) in &planned {
            let mut target = base.clone();
            for segment in segments {
                target.push(segment);
            }
            if !is_inside(&base, &target) {
                return Err(outside("Path escapes the project root."));
            }
        }
        let mut seen = HashSet::new();
        let mut conflicts = Vec::new();
        for (_, segments) in &planned {
            let key = segments.join("/");
            if !seen.insert(key.clone()) {
                conflicts.push(key);
                continue;
            }
            let mut current = base.clone();
            for (index, segment) in segments.iter().enumerate() {
                current.push(segment);
                let Some(info) = link_info(&current)? else {
                    break;
                };
                if index == segments.len() - 1 {
                    if !(upload.overwrite && info.is_file()) {
                        conflicts.push(key.clone());
                    }
                } else if !info.is_dir() {
                    conflicts.push(key.clone());
                    break;
                }
            }
        }
        if !conflicts.is_empty() {
            let shown = conflicts
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let more = match conflicts.len() {
                count if count > 3 => format!(" and {} more", count - 3),
                _ => String::new(),
            };
            let verb = if conflicts.len() == 1 { "s" } else { "" };
            return Err(exists(format!(
                "{shown}{more} already exist{verb} in the destination."
            )));
        }
        let mut entries = Vec::new();
        for (file, segments) in planned {
            let Some((name, folders)) = segments.split_last() else {
                continue;
            };
            let mut current = base.clone();
            for segment in folders {
                current.push(segment);
                match link_info(&current)? {
                    None => {
                        std::fs::create_dir(&current).map_err(fs_failed("mkdir", &current))?;
                    }
                    Some(info) if !info.is_dir() => {
                        return Err(exists(format!("{segment} is not a folder.")));
                    }
                    Some(_) => {}
                }
            }
            let target = current.join(name);
            let relative = [folder.as_str()]
                .into_iter()
                .chain(segments.iter().map(String::as_str))
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("/");
            let taken = || exists(format!("{relative} already exists."));
            let mut options = std::fs::OpenOptions::new();
            options.write(true);
            if upload.overwrite {
                if link_info(&target)?.is_some_and(|info| !info.is_file()) {
                    return Err(taken());
                }
                options.create(true).truncate(true);
            } else {
                options.create_new(true);
            }
            let mut written = options.open(&target).map_err(|error| {
                if error.kind() == ErrorKind::AlreadyExists {
                    taken()
                } else {
                    fs_failed("open", &target)(error)
                }
            })?;
            written
                .write_all(&file.data)
                .map_err(fs_failed("write", &target))?;
            entries.push(shaped(entry_of(name, &relative, "file", false))?);
        }
        Ok(entries)
    })
    .await
}

#[cfg(test)]
#[path = "tests/mutations.rs"]
mod tests;
