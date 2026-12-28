//! Which events of a recursive watch can change what a Git view shows. Windows and macOS
//! report every write below the root, also in ignored folders such as build output.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gix_index::hash::Kind;

use super::git::GitReadPort;
use crate::files::relative_slash;
use crate::ignore_rules::IgnoreMatcher;

/// One worktree: the repository, or a submodule of it.
pub(super) struct GitFilter {
    root: PathBuf,
    git_dir: Option<PathBuf>,
    matcher: IgnoreMatcher,
    index: Index,
    submodules: HashMap<String, GitFilter>,
    reads: GitReadPort,
}

impl GitFilter {
    /// `root` is the canonical worktree root, as the watcher spells it.
    pub(super) fn new(root: PathBuf, reads: GitReadPort) -> Self {
        let git_dir = (reads.directory)(&root)
            .ok()
            .map(|dir| nerve_compat::path::realpath(&dir).unwrap_or(dir));
        Self {
            matcher: IgnoreMatcher::git(&root),
            index: Index::default(),
            submodules: HashMap::new(),
            root,
            git_dir,
            reads,
        }
    }

    /// `false` only for what Git ignores and does not track. Whatever cannot be decided
    /// stays relevant.
    pub(super) fn relevant(&mut self, path: &Path) -> bool {
        let Some(relative) = relative_slash(&self.root, path) else {
            return true;
        };
        let git_dir = self.git_dir.as_deref();
        if relative.is_empty()
            || relative.split('/').next() == Some(".git")
            || git_dir.is_some_and(|dir| path.starts_with(dir))
        {
            if path.ends_with(".git/info/exclude") {
                self.reload_rules();
            }
            return true;
        }
        if path.file_name().is_some_and(|name| name == ".gitignore") {
            self.reload_rules();
            return true;
        }
        let is_dir = fs::symlink_metadata(path).is_ok_and(|info| info.is_dir());
        !self.matcher.is_ignored(path, is_dir) || self.tracked(path, &relative)
    }

    fn reload_rules(&mut self) {
        self.matcher = IgnoreMatcher::git(&self.root);
        self.submodules.clear();
    }

    /// Git tracks an ignored path that was added by force, and looks into submodules.
    fn tracked(&mut self, path: &Path, relative: &str) -> bool {
        let Some(git_dir) = &self.git_dir else {
            return true;
        };
        let Ok(index) = self.index.load(&git_dir.join("index")) else {
            return true;
        };
        let Some(index) = index else {
            return false;
        };
        if index.entry_by_path(relative.into()).is_some()
            || index
                .prefixed_entries(format!("{relative}/").as_str().into())
                .is_some()
        {
            return true;
        }
        let submodule = relative
            .match_indices('/')
            .map(|(end, _)| &relative[..end])
            .find(|parent| {
                index
                    .entry_by_path((*parent).into())
                    .is_some_and(|entry| entry.mode == gix_index::entry::Mode::COMMIT)
            });
        let Some(submodule) = submodule else {
            return false;
        };
        let (root, reads) = (&self.root, self.reads);
        self.submodules
            .entry(submodule.to_owned())
            .or_insert_with(|| {
                let root = submodule
                    .split('/')
                    .fold(root.clone(), |path, part| path.join(part));
                GitFilter::new(root, reads)
            })
            .relevant(path)
    }
}

/// The index of one worktree, read again when the file changes.
#[derive(Default)]
struct Index {
    stamp: Option<(SystemTime, u64)>,
    file: Option<gix_index::File>,
}

impl Index {
    /// `Ok(None)` when there is none yet.
    fn load(&mut self, path: &Path) -> Result<Option<&gix_index::File>, ()> {
        let info = match fs::metadata(path) {
            Ok(info) => info,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(()),
        };
        let stamp = (info.modified().map_err(|_| ())?, info.len());
        if self.stamp != Some(stamp) {
            self.file = gix_index::File::at(path, Kind::Sha1, true, Default::default()).ok();
            self.stamp = Some(stamp);
        }
        self.file.as_ref().map(Some).ok_or(())
    }
}

#[cfg(test)]
#[path = "tests/git_filter.rs"]
mod tests;
