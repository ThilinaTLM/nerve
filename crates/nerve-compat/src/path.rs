//! Real paths as Node gives them.
//!
//! Windows canonicalizes to the verbatim form (`\\?\C:\x`, `\\?\UNC\server\share\x`, the
//! latter also for a mapped network drive), which Git and other programs refuse. These
//! functions give the usual form at every length, so two real paths, and a real path and
//! one joined to it, compare component by component. The standard library adds the prefix
//! again by itself when it opens a long path.

use std::io;
use std::path::{Path, PathBuf};

/// `realpathSync`: `canonicalize` in the usual Windows form.
pub fn realpath(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    std::fs::canonicalize(path).map(plain)
}

/// The same for a path that `tokio::fs::canonicalize` returned.
pub fn plain(path: PathBuf) -> PathBuf {
    if cfg!(windows)
        && let Some(usual) = path.to_str().and_then(without_verbatim)
    {
        return usual.into();
    }
    path
}

/// The usual form of a verbatim drive or share path. `None` for any other path, and for one
/// that means something else without the prefix (a name such as `aux` or `name.`).
fn without_verbatim(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\")?;
    let (usual, names) = if let Some(share) = rest.strip_prefix(r"UNC\") {
        let mut parts = share.splitn(3, '\\');
        let (server, name) = (parts.next()?, parts.next()?);
        if server.is_empty() || name.is_empty() {
            return None;
        }
        (format!(r"\\{share}"), parts.next().unwrap_or_default())
    } else {
        let [drive, b':', b'\\', ..] = rest.as_bytes() else {
            return None;
        };
        if !drive.is_ascii_alphabetic() {
            return None;
        }
        (rest.to_owned(), &rest[3..])
    };
    let names = names.strip_suffix('\\').unwrap_or(names);
    (names.is_empty() || names.split('\\').all(is_usual_name)).then_some(usual)
}

/// Does Windows take `name` literally without the verbatim prefix?
fn is_usual_name(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with([' ', '.'])
        || name.contains(|c: char| c < ' ' || r#"<>:"/|?*"#.contains(c))
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let device = ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device));
    let port = stem.split_at_checked(3).is_some_and(|(kind, number)| {
        (kind.eq_ignore_ascii_case("COM") || kind.eq_ignore_ascii_case("LPT"))
            && matches!(
                number,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
    });
    !device && !port
}

/// [`realpath`] as a method.
pub trait RealPath {
    fn realpath(&self) -> io::Result<PathBuf>;
}

impl RealPath for Path {
    fn realpath(&self) -> io::Result<PathBuf> {
        realpath(self)
    }
}

#[cfg(test)]
#[path = "tests/path.rs"]
mod tests;
