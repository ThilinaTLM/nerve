//! Compact folders: a chain of folders that each hold only the next one shows
//! as one row (`TreeModel::set_fold_single_children`) and opens with one
//! click. The tree folds the folders that are open; this decides which ones
//! to open after the user opened the first.

use std::collections::HashMap;

use super::listing::{ViewOptions, is_expandable};
use crate::files::cache::{Directory, ProjectCache};

/// How many folders one click opens below the clicked one.
const MAX_DEPTH: usize = 16;

/// Folders the user opened whose chain is still being followed, and how many
/// more levels each may open.
#[derive(Default)]
pub struct Chains(HashMap<String, usize>);

impl Chains {
    /// The user opened `path`.
    pub fn follow(&mut self, path: &str) {
        self.0.entry(path.to_string()).or_insert(MAX_DEPTH);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The folders to open now that `cache` changed. Those still loading are
    /// kept for the next call; closed and failed ones are dropped.
    pub fn advance(&mut self, cache: &ProjectCache, options: &ViewOptions) -> Vec<String> {
        let mut open = Vec::new();
        for (path, remaining) in std::mem::take(&mut self.0) {
            if !cache.is_expanded(&path) {
                continue;
            }
            let Some(directory) = cache.directory(&path) else {
                continue;
            };
            if directory.is_busy() {
                self.0.insert(path, remaining);
                continue;
            }
            if remaining > 0
                && directory.pages_loaded > 0
                && let Some(next) = only_folder(directory, options)
            {
                self.0.insert(next.to_string(), remaining - 1);
                open.push(next.to_string());
            }
        }
        open
    }
}

/// The only visible entry of a completely listed folder, when it is a folder
/// that expands.
fn only_folder<'a>(directory: &'a Directory, options: &ViewOptions) -> Option<&'a str> {
    if directory.next_cursor.is_some() {
        return None;
    }
    let mut entries = directory.entries.iter().filter(|e| !options.is_hidden(e));
    match (entries.next(), entries.next()) {
        (Some(only), None) if is_expandable(only) => Some(&only.path),
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/compact.rs"]
mod tests;
