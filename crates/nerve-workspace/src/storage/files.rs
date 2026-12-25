//! Logical sizes per pathname: symlinks are skipped, unreadable and vanishing entries
//! are left out. Best effort, not a snapshot. Blocking calls.

use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Copy, Default)]
pub(super) struct Tally {
    pub bytes: u64,
    pub files: u64,
}

impl Tally {
    pub fn add(&mut self, other: Tally) {
        self.bytes += other.bytes;
        self.files += other.files;
    }

    fn file(&mut self, size: u64) {
        self.bytes += size;
        self.files += 1;
    }
}

#[derive(Default)]
pub(super) struct DirectoryUsage {
    pub total: Tally,
    /// Direct child directories by name, empty ones too.
    pub directories: Vec<(String, Tally)>,
    /// Direct regular files by name.
    pub root_files: Vec<(String, Option<u64>)>,
}

pub(super) fn file_size(path: &Path) -> Option<u64> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    metadata.is_file().then_some(metadata.len())
}

pub(super) fn paths_size<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Tally {
    let mut tally = Tally::default();
    for size in paths.into_iter().filter_map(file_size) {
        tally.file(size);
    }
    tally
}

/// The entries of a directory by name, as Node lists them.
pub(super) fn entries(path: &Path) -> Vec<std::fs::DirEntry> {
    let mut entries: Vec<_> = std::fs::read_dir(path)
        .map(|entries| entries.filter_map(Result::ok).collect())
        .unwrap_or_default();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    entries
}

/// `excluded` names apply only directly below `path`.
pub(super) fn scan(path: &Path, excluded: &HashSet<String>) -> DirectoryUsage {
    let mut usage = DirectoryUsage::default();
    for entry in entries(path) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if excluded.contains(&name) || kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            let nested = size_of(&entry.path());
            usage.total.add(nested);
            usage.directories.push((name, nested));
        } else if kind.is_file() {
            let size = file_size(&entry.path());
            if let Some(size) = size {
                usage.total.file(size);
            }
            usage.root_files.push((name, size));
        }
    }
    usage
}

pub(super) fn size_of(path: &Path) -> Tally {
    scan(path, &HashSet::new()).total
}
