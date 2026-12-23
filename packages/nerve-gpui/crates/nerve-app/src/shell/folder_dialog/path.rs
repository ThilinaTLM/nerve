//! Paths of the server's machine, which may be another system than this one:
//! they are text, and never `std::path`.

use crate::projects::project_key;

/// A step of the path shown above the list, and where it leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub path: String,
}

fn separator(path: &str) -> char {
    if path.starts_with('/') { '/' } else { '\\' }
}

fn join(folder: &str, name: &str, separator: char) -> String {
    if folder.ends_with(separator) {
        format!("{folder}{name}")
    } else {
        format!("{folder}{separator}{name}")
    }
}

/// What follows `folder` in `path`, when `path` is in it (or is it).
fn below<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let separator = separator(folder);
    let rest = path.strip_prefix(folder.trim_end_matches(separator))?;
    (rest.is_empty() || rest.starts_with(separator)).then(|| rest.trim_matches(separator))
}

/// The first folder on the way from `folder` down to `path`, and whether it
/// is `path` itself.
pub fn child_towards<'a>(path: &'a str, folder: &str) -> Option<(&'a str, bool)> {
    let rest = below(path, folder).filter(|rest| !rest.is_empty())?;
    Some(match rest.split_once(separator(folder)) {
        Some((first, _)) => (first, false),
        None => (rest, true),
    })
}

/// The steps to `path`. Inside the home folder they start there.
pub fn crumbs(path: &str, home: Option<&str>) -> Vec<Crumb> {
    let separator = separator(path);
    let (label, start, rest) = match home.and_then(|home| Some((home, below(path, home)?))) {
        Some((home, rest)) => ("Home".to_string(), project_key(home), rest),
        None if separator == '/' => ("/".into(), "/".into(), path.trim_matches('/')),
        None => {
            // `\\server\share` or `C:\`.
            let share = path.strip_prefix("\\\\").and_then(|rest| {
                let (server, rest) = rest.split_once('\\')?;
                let share = rest.split('\\').next()?;
                Some(2 + server.len() + 1 + share.len())
            });
            let root = &path[..share.unwrap_or_else(|| path.find('\\').unwrap_or(path.len()))];
            let start = if share.is_some() {
                root.to_string()
            } else {
                format!("{root}\\")
            };
            let rest = path[root.len()..].trim_matches('\\');
            (root.to_string(), start, rest)
        }
    };
    let mut at = start.clone();
    let mut crumbs = vec![Crumb { label, path: start }];
    for name in rest.split(separator).filter(|name| !name.is_empty()) {
        at = join(&at, name, separator);
        crumbs.push(Crumb {
            label: name.to_string(),
            path: at.clone(),
        });
    }
    crumbs
}

/// The folder that holds `path`; none for a root.
pub fn parent(path: &str) -> Option<String> {
    let key = project_key(path);
    let separator = separator(&key);
    let cut = key.rfind(separator)?;
    match &key[..cut] {
        "" if key.len() > 1 => Some("/".into()),
        "" => None,
        drive if drive.ends_with(':') => Some(format!("{drive}\\")),
        folder => Some(folder.to_string()),
    }
}

/// The typed text as a path, when it is one and not a name: `/a`, `~/a`,
/// `C:\a`. The server does not know `~`, so it is replaced here.
pub fn typed_path(text: &str, home: Option<&str>) -> Option<String> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('~') {
        let inside = rest.is_empty() || rest.starts_with(['/', '\\']);
        return inside
            .then(|| home.map(|home| format!("{}{rest}", home.trim_end_matches(['/', '\\']))))
            .flatten();
    }
    let drive = text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && text.as_bytes().get(1) == Some(&b':');
    if drive && text.len() == 2 {
        // `C:` alone is the drive's current folder, not its root.
        return Some(format!("{text}\\"));
    }
    (drive || text.starts_with(['/', '\\'])).then(|| text.to_string())
}

/// Whether a folder can have this name, as far as every system agrees.
pub fn is_name(text: &str) -> bool {
    !text.is_empty() && text != "." && text != ".." && !text.contains(['/', '\\', '\0'])
}

#[cfg(test)]
#[path = "tests/path.rs"]
mod tests;
