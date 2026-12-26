//! Coordination identity of repository paths. A key is compared, never opened.

use std::path::Path;

use nerve_files::path_key::path_key;

pub fn key(path: &Path) -> Option<String> {
    path_key(&path.to_string_lossy()).ok()
}

pub fn same(a: &Path, b: &Path) -> bool {
    key(a).is_some_and(|a| Some(a) == key(b))
}

/// `child` relative to `parent` as `/`-separated segments, in the child's own
/// spelling; `None` unless it is strictly inside.
pub fn relative_inside(parent: &Path, child: &Path) -> Option<String> {
    let parent = key(parent)?;
    let prefix = if parent.ends_with('/') {
        parent
    } else {
        format!("{parent}/")
    };
    let count = key(child)?.strip_prefix(&prefix)?.split('/').count();
    let text = child.to_string_lossy();
    let separator = |c: char| c == '/' || (cfg!(windows) && c == '\\');
    let segments: Vec<&str> = text
        .split(separator)
        .filter(|part| !part.is_empty())
        .collect();
    Some(segments[segments.len().saturating_sub(count)..].join("/"))
}

#[cfg(test)]
#[path = "tests/paths.rs"]
mod tests;
