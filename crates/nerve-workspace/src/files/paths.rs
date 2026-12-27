//! Lexical path rules shared with the client's view of a project.

use std::path::{Component, Path, PathBuf};

use url::Url;

/// `path.resolve(base, input)`: absolute, with `.` and `..` folded away.
pub fn resolve(base: &Path, input: &str) -> PathBuf {
    let joined = base.join(input);
    let joined = std::path::absolute(&joined).unwrap_or(joined);
    let mut resolved = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other),
        }
    }
    resolved
}

/// Whether `target` is `root` or below it. Both are resolved paths.
pub fn is_inside(root: &Path, target: &Path) -> bool {
    target.starts_with(root)
}

/// A path as clients send it: a `file://` URL, a Git Bash or WSL drive on
/// Windows, or a path relative to `base`.
pub fn native_path(base: &Path, input: &str) -> PathBuf {
    let mut path = nerve_compat::text::trim(input).to_string();
    if path.starts_with("file:")
        && let Some(native) = Url::parse(&path)
            .ok()
            .and_then(|url| url.to_file_path().ok())
    {
        path = native.to_string_lossy().into_owned();
    }
    if cfg!(windows) {
        path = windows_drive(&path).unwrap_or(path);
    }
    resolve(base, &path)
}

/// `/c/x` and `/mnt/c/x` name the drive `C:`.
fn windows_drive(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    let rest = rest.strip_prefix("mnt/").unwrap_or(rest);
    let mut chars = rest.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    let rest = chars.as_str();
    let rest = match rest.strip_prefix('/') {
        Some(rest) => rest,
        None if rest.is_empty() => rest,
        None => return None,
    };
    Some(format!("{}:/{rest}", drive.to_ascii_uppercase()))
}

/// The MIME type of a previewable file, from its extension.
pub fn media_mime_type(path: &str) -> Option<&'static str> {
    let clean = path.split(['?', '#']).next().unwrap_or_default();
    let name = clean.rsplit(['/', '\\']).next().unwrap_or_default();
    let dot = name.rfind('.').filter(|dot| *dot > 0)?;
    Some(match name[dot..].to_lowercase().as_str() {
        ".png" => "image/png",
        ".jpg" | ".jpeg" => "image/jpeg",
        ".gif" => "image/gif",
        ".webp" => "image/webp",
        ".bmp" => "image/bmp",
        ".avif" => "image/avif",
        ".mp4" | ".m4v" => "video/mp4",
        ".webm" => "video/webm",
        ".ogv" => "video/ogg",
        ".mov" => "video/quicktime",
        ".mkv" => "video/x-matroska",
        ".mp3" => "audio/mpeg",
        ".wav" => "audio/wav",
        ".ogg" | ".oga" | ".opus" => "audio/ogg",
        ".m4a" => "audio/mp4",
        ".aac" => "audio/aac",
        ".flac" => "audio/flac",
        ".weba" => "audio/webm",
        // Served for download and native preview; there is no player.
        ".pdf" => "application/pdf",
        _ => return None,
    })
}
