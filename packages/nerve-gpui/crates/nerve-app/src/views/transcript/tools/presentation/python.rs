//! python_exec artifacts: the files a script wrote under its artifact
//! directory (`details.artifacts`: `{ path, size? }`), as the artifact rows
//! quick_script and extension cards list. The web only counts them in a
//! chip; the native card lists them so they can be opened.

use serde_json::Value;

use super::paths::basename;
use super::view::Artifact;

/// A media type from a file extension, for the image preview decision.
pub fn media_type_for_path(path: &str) -> &'static str {
    let ext = basename(path)
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "csv" => "text/csv",
        "json" => "application/json",
        "txt" | "log" | "md" => "text/plain",
        "html" | "htm" => "text/html",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// The artifacts of a python_exec result; handles are paths relative to the
/// artifact directory (else file names).
pub fn artifacts(value: Option<&Value>, artifact_dir: Option<&str>) -> Vec<Artifact> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let dir = artifact_dir.map(|d| d.trim_end_matches(['/', '\\']));
    items
        .iter()
        .filter_map(|item| {
            let path = item.get("path")?.as_str()?.to_string();
            let handle = dir
                .and_then(|d| path.strip_prefix(d))
                .and_then(|rest| rest.strip_prefix(['/', '\\']))
                .filter(|rest| !rest.is_empty())
                .unwrap_or_else(|| basename(&path))
                .to_string();
            Some(Artifact {
                handle,
                media_type: media_type_for_path(&path).to_string(),
                bytes: item
                    .get("size")
                    .and_then(Value::as_f64)
                    .map_or(0, |s| s.max(0.) as u64),
                width: None,
                height: None,
                path,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/python.rs"]
mod tests;
