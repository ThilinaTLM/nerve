//! Which entries the tree shows and as which nodes: the preferences (hide
//! ignored, dotfiles) and the name filter over loaded folders. Ported from
//! the web's `file-explorer-tree.ts`.

use std::collections::HashSet;

use nerve_ui::components::tree::NodeSpec;

use crate::files::FilePath;
use crate::files::cache::Entry;

/// How many of a folder's last loaded entries make the next page load when
/// they scroll into view.
const PAGING_LOOKAHEAD: usize = 30;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewOptions {
    pub hide_ignored: bool,
    pub hide_dotfiles: bool,
    /// Case-insensitive name filter over loaded entries; empty for none.
    pub filter: String,
}

impl ViewOptions {
    pub fn filtering(&self) -> bool {
        !self.filter.trim().is_empty()
    }

    /// Whether the preferences hide `entry`.
    pub fn is_hidden(&self, entry: &Entry) -> bool {
        (self.hide_dotfiles && entry.name.starts_with('.'))
            || (self.hide_ignored && entry.ignored == Some(true))
    }
}

/// What the name filter leaves: the matching entries and the folders on the
/// way to them. Without a filter everything the preferences allow shows.
#[derive(Debug, Default)]
pub struct Visible {
    shown: Option<HashSet<String>>,
    /// Folders with a match below them; the tree opens them while filtering.
    pub forced_open: HashSet<String>,
}

impl Visible {
    pub fn allows(&self, path: &str) -> bool {
        self.shown.as_ref().is_none_or(|s| s.contains(path))
    }
}

/// Applies the name filter to the folders `listing` has loaded (`""` is the
/// root). Only folders that are already loaded are searched.
pub fn compute_visible<'a>(
    options: &ViewOptions,
    listing: &dyn Fn(&str) -> Option<&'a [Entry]>,
) -> Visible {
    if !options.filtering() {
        return Visible::default();
    }
    let needle = options.filter.trim().to_lowercase();
    let mut visible = Visible {
        shown: Some(HashSet::new()),
        forced_open: HashSet::new(),
    };
    walk("", options, &needle, listing, &mut visible);
    visible
}

/// Whether anything under `directory` matches; records what shows.
fn walk<'a>(
    directory: &str,
    options: &ViewOptions,
    needle: &str,
    listing: &dyn Fn(&str) -> Option<&'a [Entry]>,
    out: &mut Visible,
) -> bool {
    let Some(entries) = listing(directory) else {
        return false;
    };
    let mut any = false;
    for entry in entries.iter().filter(|e| !options.is_hidden(e)) {
        let below = is_expandable(entry) && walk(&entry.path, options, needle, listing, out);
        if below || entry.name.to_lowercase().contains(needle) {
            any = true;
            if let Some(shown) = &mut out.shown {
                shown.insert(entry.path.clone());
            }
            if below {
                out.forced_open.insert(entry.path.clone());
            }
        }
    }
    any
}

/// Symlinked folders are not followed, so they do not expand.
pub fn is_expandable(entry: &Entry) -> bool {
    entry.is_dir() && !entry.symlink
}

/// The tree nodes of one folder's listing.
pub fn child_specs(
    entries: &[Entry],
    options: &ViewOptions,
    visible: &Visible,
) -> Vec<NodeSpec<FilePath>> {
    entries
        .iter()
        .filter(|e| !options.is_hidden(e) && visible.allows(&e.path))
        .map(|e| {
            let key = FilePath::new(&e.path);
            if is_expandable(e) {
                NodeSpec::unloaded_branch(key, e.name.as_str())
            } else {
                NodeSpec::leaf(key, e.name.as_str())
            }
        })
        .collect()
}

/// The entries whose appearing on screen means the folder's next page is
/// wanted: its last few loaded ones.
pub fn paging_triggers(entries: &[Entry]) -> impl Iterator<Item = &str> {
    entries
        .iter()
        .rev()
        .take(PAGING_LOOKAHEAD)
        .map(|e| e.path.as_str())
}

#[cfg(test)]
#[path = "tests/listing.rs"]
mod tests;
