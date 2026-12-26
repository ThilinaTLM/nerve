//! One directory of a project, paged.

use nerve_compat::path::RealPath as _;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use nerve_compat::order::{LocaleOptions, locale_compare, locale_compare_with};
use nerve_contracts::paths::{ProjectPathError, ProjectPathOptions, parse_project_relative};
use nerve_contracts::{
    FilesystemProjectEntriesListParams, FilesystemProjectEntriesListResult, FilesystemProjectEntry,
};
use nerve_files::files::{DirectoryEntry, EntryKind};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{blocking, fs_failed, is_inside, resolve, shaped};
use crate::ServiceError;

const DEFAULT_LIMIT: usize = 500;
const MAX_AGE: Duration = Duration::from_secs(30);
const PAGING_WINDOW: Duration = Duration::from_secs(1);
const SETTLE: Duration = Duration::from_secs(2);
const CACHED: usize = 128;
/// The ignore files whose edits change `ignored` without touching a directory.
const IGNORE_SOURCES: [&str; 3] = [".gitignore", ".ignore", ".git/info/exclude"];

/// A client's directory path, `""` for the root.
pub fn project_relative_directory(raw: Option<&str>) -> Result<String, ServiceError> {
    let path = raw.map(nerve_compat::text::trim).unwrap_or_default();
    if path.is_empty() {
        return Ok(String::new());
    }
    parse_project_relative(path, ProjectPathOptions::default()).map_err(|reason| {
        ServiceError::internal(match reason {
            ProjectPathError::Nul | ProjectPathError::Absolute | ProjectPathError::Drive => {
                "Project directory path must be relative."
            }
            _ => "Project directory path contains an invalid segment.",
        })
    })
}

/// Kind, folded name, name and path: the order the file system module lists in.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct SortKey(u8, String, String, String);

#[derive(Serialize, Deserialize)]
struct Cursor {
    path: String,
    key: SortKey,
}

fn sort_key(entry: &DirectoryEntry) -> SortKey {
    let rank = match entry.kind {
        EntryKind::Directory => 0,
        EntryKind::File => 1,
        EntryKind::Other => 2,
    };
    SortKey(
        rank,
        nerve_compat::text::to_lower_case(&entry.name),
        entry.name.clone(),
        entry.path.clone(),
    )
}

fn same_key(left: &SortKey, right: &SortKey) -> bool {
    let numeric = LocaleOptions {
        numeric: true,
        ..LocaleOptions::default()
    };
    left.0 == right.0
        && locale_compare_with(&left.1, &right.1, numeric).is_eq()
        && locale_compare_with(&left.2, &right.2, numeric).is_eq()
        && locale_compare(&left.3, &right.3).is_eq()
}

fn decode_cursor(cursor: &str, path: &str) -> Result<SortKey, ServiceError> {
    serde_json::from_slice::<Cursor>(&nerve_compat::base64::decode(cursor))
        .ok()
        .filter(|cursor| cursor.path == path)
        .map(|cursor| cursor.key)
        .ok_or_else(invalid_cursor)
}

fn invalid_cursor() -> ServiceError {
    ServiceError::internal("Invalid or stale project directory cursor.")
}

#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    ignore_files: [Option<SystemTime>; 3],
    modified: Option<SystemTime>,
    inode: u64,
}

struct Cached {
    key: (PathBuf, PathBuf),
    stamp: Stamp,
    at: Instant,
    /// The directory had not changed for a while when it was read.
    settled: bool,
    entries: Arc<Vec<DirectoryEntry>>,
}

#[cfg(unix)]
fn inode(info: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(info)
}

#[cfg(not(unix))]
fn inode(_: &std::fs::Metadata) -> u64 {
    0
}

/// Full sorted listings, so that paging does not read a directory again. An
/// entry is good while the directory's mtime and the ignore files stand.
#[derive(Clone, Default)]
pub struct ProjectListings {
    cache: Arc<Mutex<VecDeque<Cached>>>,
}

impl ProjectListings {
    pub fn clear(&self) {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn entries(
        &self,
        root: &Path,
        directory: &Path,
        relative: &str,
        info: &std::fs::Metadata,
    ) -> Result<Arc<Vec<DirectoryEntry>>, ServiceError> {
        let key = (root.to_path_buf(), directory.to_path_buf());
        let stamp = Stamp {
            ignore_files: IGNORE_SOURCES.map(|name| {
                std::fs::metadata(root.join(name))
                    .and_then(|info| info.modified())
                    .ok()
            }),
            modified: info.modified().ok(),
            inode: inode(info),
        };
        {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            let found = cache.iter().position(|cached| cached.key == key);
            if let Some(cached) = found.and_then(|at| cache.remove(at)) {
                let age = cached.at.elapsed();
                // A directory changed right before it was read may change again
                // within the same mtime tick.
                if cached.stamp == stamp && age < MAX_AGE && (cached.settled || age < PAGING_WINDOW)
                {
                    let entries = Arc::clone(&cached.entries);
                    cache.push_back(cached);
                    return Ok(entries);
                }
            }
        }
        let entries = nerve_files::files::listing::list_directory(root, relative, true)
            .map_err(ServiceError::internal)?;
        let entries = Arc::new(entries);
        let settled = stamp
            .modified
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > SETTLE);
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.push_back(Cached {
            key,
            stamp,
            at: Instant::now(),
            settled,
            entries: Arc::clone(&entries),
        });
        if cache.len() > CACHED {
            cache.pop_front();
        }
        Ok(entries)
    }

    /// A page of one directory of the project at `directory`.
    pub async fn page(
        &self,
        directory: PathBuf,
        query: FilesystemProjectEntriesListParams,
    ) -> Result<FilesystemProjectEntriesListResult, ServiceError> {
        let relative = project_relative_directory(query.path.as_deref())?;
        let listings = self.clone();
        blocking(move || {
            let project = resolve(&directory, "");
            let root = project
                .realpath()
                .map_err(fs_failed("realpath", &project))?;
            let escaped =
                || ServiceError::internal("Project directory path escapes the project root.");
            let requested = resolve(&root, &relative);
            if !is_inside(&root, &requested) {
                return Err(escaped());
            }
            let resolved = requested
                .realpath()
                .map_err(fs_failed("realpath", &requested))?;
            if !is_inside(&root, &resolved) {
                return Err(escaped());
            }
            let info = std::fs::metadata(&resolved).map_err(fs_failed("stat", &resolved))?;
            if !info.is_dir() {
                let shown = if relative.is_empty() { "." } else { &relative };
                return Err(ServiceError::internal(format!(
                    "{shown} is not a directory."
                )));
            }
            let entries = listings.entries(&root, &resolved, &relative, &info)?;
            let mut start = 0;
            if let Some(cursor) = query.cursor.as_deref().filter(|cursor| !cursor.is_empty()) {
                let after = decode_cursor(cursor, &relative)?;
                start = entries
                    .iter()
                    .position(|entry| same_key(&sort_key(entry), &after))
                    .ok_or_else(invalid_cursor)?
                    + 1;
            }
            let limit = query.limit.map_or(DEFAULT_LIMIT, |limit| {
                usize::try_from(limit).unwrap_or(usize::MAX)
            });
            let end = entries.len().min(start.saturating_add(limit));
            let page = &entries[start..end];
            let next = page
                .last()
                .filter(|_| end < entries.len())
                .map(|last| {
                    let cursor = Cursor {
                        path: relative.clone(),
                        key: sort_key(last),
                    };
                    nerve_compat::json::stringify(&cursor)
                        .map(|json| nerve_compat::base64::encode_url(json.as_bytes()))
                })
                .transpose()
                .map_err(|error| ServiceError::internal(error.to_string()))?;
            let page: Vec<FilesystemProjectEntry> = page
                .iter()
                .map(|entry| {
                    shaped(json!({
                        "name": entry.name,
                        "path": entry.path,
                        "kind": entry.kind.as_str(),
                        "symlink": entry.symlink,
                        "ignored": entry.ignored,
                    }))
                })
                .collect::<Result<_, _>>()?;
            let mut result = json!({
                "projectId": query.project_id,
                "path": relative,
                "entries": page,
            });
            if let Some(next) = next {
                result["nextCursor"] = next.into();
            }
            shaped(result)
        })
        .await
    }
}

#[cfg(test)]
#[path = "tests/listing.rs"]
mod tests;
