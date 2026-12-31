//! Fuzzy path search over a per-project index, and the searches in contents and names.

use nerve_compat::path::RealPath as _;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nerve_contracts::{
    FilesystemProjectContentSearchParams, FilesystemProjectContentSearchResult,
    FilesystemProjectEntriesSearchResult, FilesystemProjectPathsSearchParams,
    FilesystemProjectPathsSearchResult,
};
use nerve_files::files::{ContentOptions, PathIndex, PathKind, SearchError};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{blocking, fs_failed, resolve, shaped};
use crate::ServiceError;

const DEFAULT_PATH_LIMIT: u64 = 50;
const INDEX_IDLE: Duration = Duration::from_secs(10 * 60);
/// A rebuild after this long covers missed change notifications.
const STALE: Duration = Duration::from_secs(30);
const MAX_ENTRIES: usize = 500_000;

struct ProjectIndex {
    root: PathBuf,
    index: Arc<PathIndex>,
    built: Instant,
    used: Instant,
}

/// One path index per project, created on first use and dropped when idle.
#[derive(Clone, Default)]
pub struct PathIndexes {
    indexes: Arc<Mutex<HashMap<String, ProjectIndex>>>,
}

fn real_root(directory: &Path) -> Result<PathBuf, ServiceError> {
    let project = resolve(directory, "");
    project.realpath().map_err(fs_failed("realpath", &project))
}

impl PathIndexes {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, ProjectIndex>> {
        self.indexes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Drops the index once nothing used it for a while.
    fn expire(&self, project_id: String, index: &Arc<PathIndex>) {
        let (indexes, index) = (self.clone(), Arc::downgrade(index));
        tokio::spawn(async move {
            let mut wait = INDEX_IDLE;
            loop {
                tokio::time::sleep(wait).await;
                let mut held = indexes.lock();
                let Some(found) = held.get(&project_id) else {
                    return;
                };
                if !std::ptr::eq(Arc::as_ptr(&found.index), index.as_ptr()) {
                    return;
                }
                let idle = found.used.elapsed();
                if idle >= INDEX_IDLE {
                    held.remove(&project_id);
                    return;
                }
                wait = INDEX_IDLE - idle;
            }
        });
    }

    fn get(&self, project_id: &str, directory: &Path) -> Result<Arc<PathIndex>, ServiceError> {
        let root = real_root(directory)?;
        let mut held = self.lock();
        if let Some(found) = held.get_mut(project_id)
            && found.root == root
        {
            found.used = Instant::now();
            return Ok(Arc::clone(&found.index));
        }
        let index = Arc::new(
            PathIndex::new(root.clone(), Some(MAX_ENTRIES)).map_err(ServiceError::internal)?,
        );
        let now = Instant::now();
        held.insert(
            project_id.to_string(),
            ProjectIndex {
                root,
                index: Arc::clone(&index),
                built: now,
                used: now,
            },
        );
        drop(held);
        self.expire(project_id.to_string(), &index);
        Ok(index)
    }

    /// Project files changed; `None` means unknown ones.
    pub fn changed(&self, project_id: &str, paths: Option<&[String]>) {
        let index = {
            let mut held = self.lock();
            let Some(found) = held.get_mut(project_id) else {
                return;
            };
            found.built = Instant::now();
            Arc::clone(&found.index)
        };
        let paths = paths.map(<[String]>::to_vec).unwrap_or_default();
        tokio::task::spawn_blocking(move || match paths.is_empty() {
            true => index.rebuild(),
            false => index.apply_changes(paths),
        });
    }

    pub fn close(&self, project_id: &str) {
        self.lock().remove(project_id);
    }

    pub fn close_all(&self) {
        self.lock().clear();
    }

    pub async fn search(
        &self,
        directory: PathBuf,
        request: FilesystemProjectPathsSearchParams,
    ) -> Result<FilesystemProjectPathsSearchResult, ServiceError> {
        let handle = tokio::runtime::Handle::current();
        let indexes = self.clone();
        blocking(move || {
            let _runtime = handle.enter();
            let index = indexes.get(&request.project_id, &directory)?;
            {
                let mut held = indexes.lock();
                if let Some(found) = held.get_mut(&request.project_id)
                    && found.built.elapsed() > STALE
                {
                    // Serve the current results meanwhile.
                    found.built = Instant::now();
                    let stale = Arc::clone(&found.index);
                    handle.spawn_blocking(move || stale.rebuild());
                }
            }
            let kinds: Option<Vec<PathKind>> = request.kinds.as_ref().map(|kinds| {
                kinds
                    .iter()
                    .filter_map(|kind| match serde_json::to_value(kind).ok()?.as_str()? {
                        "file" => Some(PathKind::File),
                        "directory" => Some(PathKind::Directory),
                        _ => None,
                    })
                    .collect()
            });
            let limit = request.limit.unwrap_or(DEFAULT_PATH_LIMIT);
            let found = index.search(
                &request.query,
                usize::try_from(limit).unwrap_or(usize::MAX),
                kinds.as_deref(),
            );
            let matches: Vec<Value> = found
                .matches
                .into_iter()
                .map(|found| {
                    json!({
                        "path": found.path,
                        "kind": found.kind.as_str(),
                        "score": found.score,
                        "positions": found.positions,
                    })
                })
                .collect();
            shaped(json!({ "matches": matches, "incomplete": found.incomplete }))
        })
        .await
    }
}

fn search_error(error: SearchError) -> ServiceError {
    match error {
        SearchError::InvalidPattern {
            description,
            column,
        } => {
            let mut details = json!({ "code": "INVALID_SEARCH_PATTERN" });
            if let Some(column) = column {
                details["column"] = column.into();
            }
            ServiceError::new(
                422,
                "INVALID_SEARCH_PATTERN",
                nerve_compat::text::trim(&description),
            )
            .with_details(details)
        }
        other => ServiceError::new(400, "CONTENT_SEARCH_FAILED", other.to_string()),
    }
}

fn options(request: FilesystemProjectContentSearchParams) -> ContentOptions {
    ContentOptions {
        query: request.query,
        regex: request.regex.unwrap_or_default(),
        case_sensitive: request.case_sensitive.unwrap_or_default(),
        whole_word: request.whole_word.unwrap_or_default(),
        include: request.include.unwrap_or_default(),
        exclude: request.exclude.unwrap_or_default(),
        include_ignored: request.include_ignored.unwrap_or_default(),
        max_results: Some(usize::try_from(request.max_results.unwrap_or(2_000)).unwrap_or(2_000)),
        max_preview_chars: Some(240),
        timeout: Some(Duration::from_secs(10)),
    }
}

/// Files and folders by name, binary files included.
pub async fn search_entries(
    directory: PathBuf,
    request: FilesystemProjectContentSearchParams,
    cancel: &CancellationToken,
) -> Result<FilesystemProjectEntriesSearchResult, ServiceError> {
    let root = blocking(move || real_root(&directory)).await?;
    let found = nerve_files::files::search_entries(root, options(request), cancel)
        .await
        .map_err(search_error)?;
    let entries: Vec<Value> = found
        .entries
        .into_iter()
        .map(|entry| {
            json!({ "path": entry.path, "kind": entry.kind.as_str(), "ranges": entry.ranges })
        })
        .collect();
    shaped(json!({
        "entries": entries,
        "truncated": found.truncated,
        "searchedEntries": found.searched_entries,
    }))
}

pub async fn search_content(
    directory: PathBuf,
    request: FilesystemProjectContentSearchParams,
    cancel: &CancellationToken,
) -> Result<FilesystemProjectContentSearchResult, ServiceError> {
    let root = blocking(move || real_root(&directory)).await?;
    let found = nerve_files::files::search_content(root, options(request), cancel)
        .await
        .map_err(search_error)?;
    let files: Vec<Value> = found
        .files
        .into_iter()
        .map(|file| {
            let matches: Vec<Value> = file
                .matches
                .into_iter()
                .map(|line| json!({ "line": line.line, "text": line.text, "ranges": line.ranges }))
                .collect();
            json!({ "path": file.path, "matches": matches })
        })
        .collect();
    shaped(json!({
        "files": files,
        "truncated": found.truncated,
        "searchedFiles": found.searched_files,
    }))
}

#[cfg(test)]
#[path = "tests/search.rs"]
mod tests;
