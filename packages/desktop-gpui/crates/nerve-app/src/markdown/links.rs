//! Where a Markdown link goes: a URL opens in the browser, a local path or
//! `file://` link in the system's default app (until the file viewer takes
//! them over).

use std::path::Path;

use gpui::App;

/// Port of `parseLocalFileHref` (`ui-kit/src/lib/display/path-links.ts`):
/// the local path a link points at, or `None` for anchors and any other URL.
pub fn parse_local_file_href(href: &str) -> Option<String> {
    let value = href.trim();
    if value.is_empty() || value.starts_with('#') {
        return None;
    }
    if value.len() >= 7 && value[..7].eq_ignore_ascii_case("file://") {
        let rest = &value[7..];
        let (authority, path) = match rest.find('/') {
            Some(i) => rest.split_at(i),
            None => (rest, ""),
        };
        let path = path.split(['?', '#']).next().unwrap_or("");
        let decoded = percent_decode(path)?;
        if !authority.is_empty() {
            return Some(format!("//{authority}{decoded}"));
        }
        return Some(strip_drive_slash(&decoded).to_string());
    }
    if has_scheme(value) && !is_windows_drive_root(value) {
        return None;
    }
    percent_decode(value.split(['?', '#']).next().unwrap_or(""))
}

/// Port of `splitPathLineSuffix`: `src/a.rs:42` → (`src/a.rs`, 42).
pub fn split_path_line_suffix(path: &str) -> (&str, Option<u32>) {
    let Some(index) = path.rfind(':') else {
        return (path, None);
    };
    if index == 0 || (index == 1 && path.as_bytes()[0].is_ascii_alphabetic()) {
        return (path, None);
    }
    match path[index + 1..].parse::<u32>() {
        Ok(line) if line > 0 && path[index + 1..].bytes().all(|b| b.is_ascii_digit()) => {
            (&path[..index], Some(line))
        }
        _ => (path, None),
    }
}

/// Opens `href`: web URLs in the browser, local absolute paths with the
/// system's default app. Anything else (anchors, scripts) does nothing.
pub fn open(href: &str, cx: &App) {
    log::debug!("opening link {href}");
    if let Some(local) = parse_local_file_href(href) {
        let (path, _line) = split_path_line_suffix(&local);
        if path.starts_with('/') || is_windows_drive_root(path) {
            cx.open_with_system(Path::new(path));
        }
        return;
    }
    let lower = href.trim().to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        cx.open_url(href.trim());
    }
}

fn has_scheme(value: &str) -> bool {
    let mut chars = value.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && value.find(':').is_some_and(|i| {
            value[..i]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        })
}

fn is_windows_drive_root(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
}

/// `/C:/x` → `C:/x`.
fn strip_drive_slash(path: &str) -> &str {
    let b = path.as_bytes();
    if b.len() >= 4 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' && b[3] == b'/' {
        &path[1..]
    } else {
        path
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = input.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
#[path = "tests/links.rs"]
mod tests;
