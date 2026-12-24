//! The identity of a path for coordination (lanes, queues, caches). Never use a key
//! for file or CLI I/O: it is not an authorization of the path, and on Windows it is
//! case-folded and drops the `\\?\` prefix that `canonicalize` adds.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStyle {
    Posix,
    Windows,
}

pub const NATIVE_STYLE: PathStyle = if cfg!(windows) {
    PathStyle::Windows
} else {
    PathStyle::Posix
};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("Git lane requires an absolute repository path")]
pub struct RelativePath;

pub fn path_key(path: &str) -> Result<String, RelativePath> {
    path_key_as(path, NATIVE_STYLE)
}

pub fn path_key_as(path: &str, style: PathStyle) -> Result<String, RelativePath> {
    match style {
        PathStyle::Posix => {
            let rest = path.strip_prefix('/').ok_or(RelativePath)?;
            Ok(format!("/{}", normalize(rest.split('/')).join("/")))
        }
        PathStyle::Windows => windows_key(path),
    }
}

/// `.` and empty segments dropped, `..` applied; `..` above the root is dropped.
fn normalize<'a>(segments: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut result = Vec::new();
    for segment in segments {
        match segment {
            "" | "." => {}
            ".." => {
                result.pop();
            }
            _ => result.push(segment),
        }
    }
    result
}

fn strip_prefix_ignore_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let head = value.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &value[prefix.len()..])
}

fn is_drive(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn windows_key(path: &str) -> Result<String, RelativePath> {
    let mut spelling = path.replace('\\', "/");
    if let Some(rest) = strip_prefix_ignore_case(&spelling, "//?/unc/") {
        spelling = format!("//{rest}");
    } else if let Some(rest) = spelling.strip_prefix("//?/")
        && is_drive(rest)
        && rest[2..].starts_with('/')
    {
        spelling = rest.to_string();
    }
    let key = if let Some(unc) = spelling.strip_prefix("//") {
        let mut parts = unc.split('/').filter(|part| !part.is_empty());
        let (Some(server), Some(share)) = (parts.next(), parts.next()) else {
            return Ok(format!(
                "/{}",
                normalize(unc.split('/')).join("/").to_lowercase()
            ));
        };
        let mut key = format!("//{server}/{share}");
        for segment in normalize(parts) {
            key.push('/');
            key.push_str(segment);
        }
        key
    } else if is_drive(&spelling) && spelling[2..].starts_with('/') {
        format!(
            "{}/{}",
            &spelling[..2],
            normalize(spelling[3..].split('/')).join("/")
        )
    } else if let Some(rest) = spelling.strip_prefix('/') {
        format!("/{}", normalize(rest.split('/')).join("/"))
    } else {
        return Err(RelativePath);
    };
    let mut key = key.to_lowercase();
    while key.len() > 1 && key.ends_with('/') {
        key.pop();
    }
    if key.len() == 2 && is_drive(&key) {
        key.push('/');
    }
    Ok(key)
}

/// `child` relative to `parent` as `/`-separated segments in the child's own
/// spelling; `None` unless it is strictly inside.
pub fn relative_path_inside(
    parent: &str,
    child: &str,
    style: PathStyle,
) -> Result<Option<String>, RelativePath> {
    let parent = path_key_as(parent, style)?;
    let child_key = path_key_as(child, style)?;
    let base = parent.strip_suffix('/').unwrap_or(&parent);
    let Some(rest) = child_key
        .strip_prefix(base)
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|rest| !rest.is_empty())
    else {
        return Ok(None);
    };
    let count = rest.split('/').count();
    let separators: &[char] = match style {
        PathStyle::Posix => &['/'],
        PathStyle::Windows => &['/', '\\'],
    };
    let segments: Vec<&str> = child
        .split(separators)
        .filter(|segment| !segment.is_empty())
        .collect();
    Ok(Some(
        segments[segments.len().saturating_sub(count)..].join("/"),
    ))
}

#[cfg(test)]
#[path = "tests/path_key.rs"]
mod tests;
