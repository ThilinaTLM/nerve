//! Request paths are normalised as a WHATWG URL before anything matches them,
//! and ids that are credentials never reach a log.

use axum::http::Uri;

/// `uri` with dot segments (also `%2e`) resolved. `None` when it has no path form.
pub fn normalize(uri: &Uri) -> Option<Uri> {
    let requested = uri.path_and_query()?.as_str();
    if !requested.starts_with('/') {
        return None;
    }
    let url = url::Url::parse(&format!("http://localhost{requested}")).ok()?;
    let mut path = url.path().to_owned();
    if let Some(query) = url.query() {
        path.push('?');
        path.push_str(query);
    }
    path.parse().ok()
}

/// The path as it may be written to a log or an error.
pub fn loggable(path: &str) -> String {
    let mut segments: Vec<&str> = path.split('/').collect();
    let hidden = match segments.as_slice() {
        ["", "ext-frame", token, _, ..] if token.len() == 64 => Some((2, ":token")),
        ["", "api", "filesystem", "html-preview", id, ..] if !id.is_empty() => Some((4, ":id")),
        ["", "html-preview", id, ..] if !id.is_empty() => Some((2, ":id")),
        _ => None,
    };
    if let Some((index, replacement)) = hidden {
        segments[index] = replacement;
    }
    segments.join("/")
}

#[cfg(test)]
#[path = "tests/path.rs"]
mod tests;
