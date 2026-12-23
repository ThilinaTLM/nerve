//! The directory cache of one project: listings keyed by project-relative
//! path (`""` is the root), the expanded folders, and the state transitions
//! of paged loading. No GPUI; ported from the web's
//! `file-explorer-actions.svelte.ts`.

use std::collections::HashMap;

use super::paths::{is_same_or_descendant, parent_path, retarget_path};

/// Entries per `filesystem.project.entries.list` page.
pub const PAGE_SIZE: u64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Directory,
    Other,
}

/// A listed file, folder or other entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub kind: EntryKind,
    pub symlink: bool,
    /// The daemon's ignore rules; `None` when it could not evaluate them.
    pub ignored: Option<bool>,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.kind == EntryKind::Directory
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadKind {
    /// The first page of a folder not listed yet.
    First,
    /// The next page, after the last loaded one.
    Append,
    /// Reloads the pages already loaded, keeping the old listing on screen.
    Refresh,
}

/// What to ask the daemon for, as decided by [`Directory::begin`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadRequest {
    pub kind: LoadKind,
    /// Identifies the load; a result of an older generation is dropped.
    pub generation: u64,
    /// Where to continue (`Append`).
    pub cursor: Option<String>,
    /// How many pages to fetch (`Refresh` reloads all pages it held).
    pub pages: u32,
}

/// A load's result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub entries: Vec<Entry>,
    pub next_cursor: Option<String>,
    pub pages: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Directory {
    pub path: String,
    pub entries: Vec<Entry>,
    /// Set while more pages follow.
    pub next_cursor: Option<String>,
    pub pages_loaded: u32,
    pub loading: bool,
    pub refreshing: bool,
    generation: u64,
    /// Its contents may have changed unseen; reload when it is shown again.
    pub stale: bool,
    pub error: Option<String>,
    /// Changes whenever the listing or its error does, so views rebuild only
    /// the folders that changed.
    pub revision: u64,
}

impl Directory {
    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_string(),
            ..Self::default()
        }
    }

    pub fn is_busy(&self) -> bool {
        self.loading || self.refreshing
    }

    /// Starts a load, or `None` when one is running (or there is no next
    /// page to append).
    pub fn begin(&mut self, kind: LoadKind) -> Option<LoadRequest> {
        if self.is_busy() {
            return None;
        }
        if kind == LoadKind::Append && self.next_cursor.is_none() {
            return None;
        }
        self.generation += 1;
        match kind {
            LoadKind::Refresh => self.refreshing = true,
            _ => self.loading = true,
        }
        if self.error.take().is_some() {
            self.revision += 1;
        }
        Some(LoadRequest {
            kind,
            generation: self.generation,
            cursor: (kind == LoadKind::Append)
                .then(|| self.next_cursor.clone())
                .flatten(),
            pages: match kind {
                LoadKind::Refresh => self.pages_loaded.max(1),
                _ => 1,
            },
        })
    }

    /// Applies a result; `false` when it was superseded.
    pub fn finish(&mut self, request: &LoadRequest, loaded: Loaded) -> bool {
        if request.generation != self.generation {
            return false;
        }
        if request.kind == LoadKind::Append {
            // Merge by path: an entry listed twice keeps its first place.
            for entry in loaded.entries {
                match self.entries.iter_mut().find(|e| e.path == entry.path) {
                    Some(existing) => *existing = entry,
                    None => self.entries.push(entry),
                }
            }
            self.pages_loaded += loaded.pages;
        } else {
            self.entries = loaded.entries;
            self.pages_loaded = loaded.pages;
        }
        self.next_cursor = loaded.next_cursor;
        self.revision += 1;
        self.stale = false;
        self.loading = false;
        self.refreshing = false;
        true
    }

    /// Records a failure (the listing it had stays); `false` when superseded.
    pub fn fail(&mut self, request: &LoadRequest, message: String) -> bool {
        if request.generation != self.generation {
            return false;
        }
        self.error = Some(message);
        self.revision += 1;
        self.loading = false;
        self.refreshing = false;
        true
    }

    /// Whether the user scrolled near the end and more pages can load.
    #[allow(dead_code)] // `begin` makes the same check
    pub fn can_append(&self) -> bool {
        self.next_cursor.is_some() && !self.is_busy() && self.error.is_none()
    }
}

/// The listings and expansion of one project.
#[derive(Default)]
pub struct ProjectCache {
    directories: HashMap<String, Directory>,
    /// In expansion order, which decides what the monitor cap keeps.
    expanded: Vec<String>,
}

impl ProjectCache {
    pub fn directory(&self, path: &str) -> Option<&Directory> {
        self.directories.get(path)
    }

    pub fn directory_mut(&mut self, path: &str) -> &mut Directory {
        self.directories
            .entry(path.to_string())
            .or_insert_with(|| Directory::new(path))
    }

    pub fn directories(&self) -> impl Iterator<Item = &Directory> {
        self.directories.values()
    }

    /// The entry listed at `path`, if its folder is cached.
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.directory(parent_path(path))?
            .entries
            .iter()
            .find(|e| e.path == path)
    }

    pub fn is_expanded(&self, path: &str) -> bool {
        self.expanded.iter().any(|p| p == path)
    }

    /// Expanded folders in expansion order.
    pub fn expanded(&self) -> &[String] {
        &self.expanded
    }

    /// Starts the root's first load unless it has one (or failed: retry).
    pub fn begin_root(&mut self) -> Option<LoadRequest> {
        match self.directories.get("") {
            Some(root) if root.error.is_none() => None,
            _ => self.directory_mut("").begin(LoadKind::First),
        }
    }

    /// Expands a folder, returning the load it needs. Symlinked folders do
    /// not expand (the daemon does not follow them).
    pub fn expand(&mut self, path: &str) -> Option<(String, LoadRequest)> {
        if self.entry(path).is_some_and(|e| e.symlink) {
            return None;
        }
        if !self.is_expanded(path) {
            self.expanded.push(path.to_string());
        }
        let request = match self.directories.get_mut(path) {
            None => self.directory_mut(path).begin(LoadKind::First),
            Some(d) if d.stale => d.begin(LoadKind::Refresh),
            Some(_) => None,
        };
        request.map(|r| (path.to_string(), r))
    }

    /// Collapses a folder; it and what is cached under it may now go
    /// unnoticed changes, so they are stale.
    pub fn collapse(&mut self, path: &str) {
        self.expanded.retain(|p| p != path);
        for directory in self.directories.values_mut() {
            if is_same_or_descendant(&directory.path, path) {
                directory.stale = true;
            }
        }
    }

    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        for directory in self.directories.values_mut() {
            if !directory.path.is_empty() {
                directory.stale = true;
            }
        }
    }

    /// Marks one listing stale without reloading it.
    pub fn mark_stale(&mut self, path: &str) {
        if let Some(d) = self.directories.get_mut(path) {
            d.stale = true;
        }
    }

    /// Forgets `path` and everything under it (it was deleted).
    pub fn discard(&mut self, path: &str) {
        self.directories
            .retain(|p, _| !is_same_or_descendant(p, path));
        self.expanded.retain(|p| !is_same_or_descendant(p, path));
    }

    /// Moves the expansion of `from` to `to` after a rename or move, and
    /// drops the cached listings under `from`.
    pub fn retarget(&mut self, from: &str, to: &str) {
        for path in &mut self.expanded {
            if is_same_or_descendant(path, from) {
                *path = retarget_path(path, from, to);
            }
        }
        self.directories
            .retain(|p, _| !is_same_or_descendant(p, from));
    }

    /// The folders the daemon should watch: the root and the expanded ones.
    pub fn monitored_directories(&self) -> Vec<String> {
        std::iter::once(String::new())
            .chain(self.expanded.iter().filter(|p| !p.is_empty()).cloned())
            .collect()
    }

    /// The folders a refresh reloads: the monitored ones that are cached,
    /// limited to `directories` when given.
    pub fn refresh_targets(&self, directories: Option<&[String]>) -> Vec<String> {
        let active = self.monitored_directories();
        let wanted: Vec<String> = match directories {
            Some(list) => {
                let mut unique: Vec<String> = Vec::new();
                for d in list {
                    if active.contains(d) && !unique.contains(d) {
                        unique.push(d.clone());
                    }
                }
                unique
            }
            None => active,
        };
        wanted
            .into_iter()
            .filter(|p| self.directories.contains_key(p))
            .collect()
    }

    /// Cached folders that a change notice names but nothing watches or
    /// shows: they are only marked stale.
    pub fn mark_unmonitored_stale(&mut self, directories: &[String]) {
        let active = self.monitored_directories();
        for path in directories {
            if !active.contains(path) {
                self.mark_stale(path);
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/cache.rs"]
mod tests;
