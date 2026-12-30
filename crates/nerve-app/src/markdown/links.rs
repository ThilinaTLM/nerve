//! Where a Markdown link goes: a URL opens in the browser, a local path or
//! `file://` link in a file tab.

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

/// Opens a URL that is data: nothing happens unless it is a web page.
pub fn open_web(url: &str, cx: &mut App) {
    if crate::views::transcript::tools::ansi::is_safe_web_url(url) {
        cx.open_url(url);
    } else {
        tracing::warn!("not opening a link that is not a web page: {url}");
    }
}

/// Opens `href`: web URLs in the browser, local absolute paths with the
/// system's default app. Anything else (anchors, scripts) does nothing.
pub fn open(href: &str, cx: &mut App) {
    tracing::debug!("opening link {href}");
    if let Some(local) = parse_local_file_href(href) {
        let (path, line) = split_path_line_suffix(&local);
        if path.starts_with('/') || is_windows_drive_root(path) {
            crate::files::open::open_path(path, line, cx);
        }
        return;
    }
    let lower = href.trim().to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        cx.open_url(href.trim());
    }
}

/// Whether an image's address can be opened: a file or a web page, not data.
pub fn can_open_image(src: &str) -> bool {
    parse_local_file_href(src).is_some_and(|path| !path.is_empty()) || is_web(src)
}

/// Opens the image at `src`: a file in a tab, a web address in the browser.
/// Unlike a link, a relative path counts as one from the project's directory,
/// which is how agents name the screenshots they made.
pub fn open_image(src: &str, cx: &mut App) {
    match relative_image(src) {
        Some(path) => crate::files::open::open_path(&path, None, cx),
        None => open(src, cx),
    }
}

/// The project path of an image written with a relative one.
fn relative_image(src: &str) -> Option<String> {
    let path = parse_local_file_href(src)?;
    if path.is_empty() || path.starts_with('/') || is_windows_drive_root(&path) {
        return None;
    }
    // A path that leaves the project stays as written; its tab says why it
    // cannot be shown.
    Some(crate::files::previews::resolve_relative("", src).unwrap_or(path))
}

fn is_web(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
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
