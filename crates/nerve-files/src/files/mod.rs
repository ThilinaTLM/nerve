//! Ignore-aware project file primitives: directory listing, a fuzzy path index
//! and the searches in file contents and in names.
pub mod agent_search;
mod api;
pub mod content;
pub mod entry_search;
pub mod listing;
pub mod path_index;

use std::path::{Component, Path, PathBuf};

pub use agent_search::{FindOptions, FindOutput, GrepLine, GrepOptions, GrepOutput};
pub use api::{SearchError, find_files, grep, list_directory, search_content, search_entries};
pub use content::{ContentOptions, ContentSearchOutput};
pub use entry_search::{EntryMatch, EntrySearchOutput};
pub use listing::{DirectoryEntry, EntryKind};
pub use path_index::{PathIndex, PathKind, PathMatch, PathSearchOutput};

/// Validates a project-relative path ("" is the root) and joins it to `root`.
pub fn resolve_relative(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut joined = root.to_path_buf();
    for segment in relative.split(['/', '\\']).filter(|part| !part.is_empty()) {
        if segment == "." {
            continue;
        }
        if !is_normal_segment(segment) {
            return Err(format!("Invalid project path segment: {segment}"));
        }
        joined.push(segment);
    }
    Ok(joined)
}

/// One plain path segment: not `.`/`..`, a root, or a Windows drive/UNC prefix (`C:`), any of
/// which would make `Path::join` escape or replace the base.
pub fn is_normal_segment(segment: &str) -> bool {
    let mut components = Path::new(segment).components();
    matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(_)), None)
    )
}

/// Project-relative path with "/" separators; `None` outside the root.
pub fn relative_slash(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let mut out = String::new();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return None;
        };
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(name.to_str()?);
    }
    Some(out)
}
