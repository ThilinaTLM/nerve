//! `resolve_launch_working_directory`: both path flavours, decided by the path's shape.

use crate::ServiceError;

fn is_windows(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with('\\')
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'))
}

fn is_absolute(path: &str, windows: bool) -> bool {
    if windows {
        path.starts_with(['\\', '/']) || is_windows(path)
    } else {
        path.starts_with('/')
    }
}

/// `path.resolve` of an absolute path: no `.`, `..`, doubled or trailing separators.
fn normalize(path: &str, windows: bool) -> String {
    let separator = if windows { '\\' } else { '/' };
    let split: &[char] = if windows { &['\\', '/'] } else { &['/'] };
    let unc = windows && path.starts_with(['\\', '/']) && path[1..].starts_with(['\\', '/']);
    let drive = windows && path.as_bytes().get(1) == Some(&b':');
    let (mut root, rest) = if drive {
        (format!("{}{separator}", &path[..2]), &path[2..])
    } else {
        (separator.to_string(), path)
    };
    let mut parts = Vec::new();
    for part in rest.split(split).filter(|part| !part.is_empty()) {
        match part {
            "." => {}
            // The server and share of a UNC path cannot be left.
            ".." if unc && parts.len() <= 2 => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    if unc {
        root.push(separator);
    }
    root.push_str(&parts.join(&separator.to_string()));
    if unc && parts.len() == 2 {
        root.push(separator);
    }
    root
}

pub fn resolve_launch_working_directory(
    input: &str,
    base: Option<&str>,
) -> Result<String, ServiceError> {
    let windows = is_windows(input);
    if is_absolute(input, windows) {
        return Ok(normalize(input, windows));
    }
    let Some(base) = base.filter(|base| !base.is_empty()) else {
        return Err(ServiceError::internal(
            "Launch working directory must be an absolute path",
        ));
    };
    let windows = is_windows(base);
    if !is_absolute(base, windows) {
        return Err(ServiceError::internal(
            "Launch working directory base must be an absolute path",
        ));
    }
    Ok(normalize(&format!("{base}/{input}"), windows))
}
