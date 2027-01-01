//! Project-relative path helpers (`""` is the project root, `/` separates),
//! ported from the web's `file-explorer-paths.ts`.

use std::sync::Arc;

/// A project-relative path as a tree key (and drag payload item): cheap to
/// clone, and distinct from other trees' keys, so a drop target can tell
/// file rows from, say, git rows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FilePath(pub Arc<str>);

impl FilePath {
    pub fn new(path: &str) -> Self {
        Self(path.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The parent directory; `""` for top-level entries.
pub fn parent_path(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

pub fn base_name(path: &str) -> &str {
    path.rfind('/').map_or(path, |i| &path[i + 1..])
}

pub fn join_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

/// Whether `path` is `ancestor` or lives under it (everything is under `""`).
pub fn is_same_or_descendant(path: &str, ancestor: &str) -> bool {
    ancestor.is_empty()
        || path == ancestor
        || path
            .strip_prefix(ancestor)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Rewrites `path` when it equals or lives under `from`, else returns it.
pub fn retarget_path(path: &str, from: &str, to: &str) -> String {
    if path == from {
        to.to_string()
    } else if let Some(rest) = path.strip_prefix(from).filter(|r| r.starts_with('/')) {
        format!("{to}{rest}")
    } else {
        path.to_string()
    }
}

/// `name copy.ext`, `name copy 2.ext`, …: the first name not in `taken`.
pub fn duplicate_name(
    name: &str,
    is_dir: bool,
    taken: &std::collections::HashSet<String>,
) -> String {
    let dot = if is_dir { None } else { name.rfind('.') };
    let (stem, extension) = match dot {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1..)
        .map(|n| {
            if n == 1 {
                format!("{stem} copy{extension}")
            } else {
                format!("{stem} copy {n}{extension}")
            }
        })
        .find(|candidate| !taken.contains(candidate))
        .expect("the range is unbounded")
}

/// Drops paths nested under another path of the list (they travel with it),
/// keeping the order of the rest.
pub fn top_level_paths(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .enumerate()
        .filter(|(i, path)| {
            !paths.iter().enumerate().any(|(j, other)| {
                other != *path && is_same_or_descendant(path, other) || (other == *path && j < *i)
            })
        })
        .map(|(_, p)| p.clone())
        .collect()
}

/// The message to show for a failed file operation: the daemon's error codes
/// in friendly words (ported from `file-operation-errors.ts`).
pub fn describe_operation_error(error: &str) -> String {
    const MESSAGES: [(&str, &str); 6] = [
        (
            "PROJECT_ENTRY_EXISTS",
            "An item with that name already exists there.",
        ),
        (
            "PROJECT_ENTRY_INTO_SELF",
            "A folder cannot be moved or copied into itself.",
        ),
        (
            "PROJECT_ENTRY_NOT_FOUND",
            "That item no longer exists. Refresh the tree.",
        ),
        (
            "INVALID_PROJECT_PATH",
            "That name or location is not valid.",
        ),
        (
            "FILE_PATH_OUTSIDE_PROJECT",
            "That location is outside the project.",
        ),
        (
            "INVALID_UPLOAD_NAME",
            "A dropped file has a name that cannot be written.",
        ),
    ];
    MESSAGES
        .iter()
        .find(|(code, _)| error.contains(code))
        .map(|(_, message)| (*message).to_string())
        .unwrap_or_else(|| {
            if error.trim().is_empty() {
                "The file operation failed.".to_string()
            } else {
                error.to_string()
            }
        })
}

/// Whether `path` starts at a drive's root: `C:\` or `C:/`.
pub fn is_windows_drive_root(path: &str) -> bool {
    matches!(path.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

/// Whether `path` is absolute on the system it comes from, which may be
/// another one than this client's (a browser, a remote daemon): `Path` only
/// knows the paths of the system it was built for.
pub fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || path.starts_with(r"\\") || is_windows_drive_root(path)
}

/// `path` with one kind of separator. Project paths are joined with `/`,
/// which the Windows shell does not take when it shows a file in its folder.
/// The path's own shape decides, as it may be another machine's: only a drive
/// (`C:`) or a share (`\\\\server`) is a Windows path.
pub fn native(path: &str) -> String {
    let drive = path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && path.as_bytes().get(1) == Some(&b':');
    if drive || path.starts_with(r"\\") {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

/// The absolute path of the project path `relative` (empty: the folder
/// itself) under `directory`.
pub fn join_native(directory: &str, relative: &str) -> String {
    if relative.is_empty() {
        return native(directory);
    }
    let windows_root = directory.ends_with('\\');
    let directory = match directory.strip_suffix('/') {
        Some(trimmed) => trimmed,
        None if windows_root => directory.trim_end_matches('\\'),
        None => directory,
    };
    native(&format!("{directory}/{relative}"))
}

#[cfg(test)]
#[path = "tests/paths.rs"]
mod tests;
