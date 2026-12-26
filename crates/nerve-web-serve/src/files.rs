//! The browser build: embedded in the program, or read from a directory while
//! developing (`--dist`).
//!
//! `cargo xtask web-build` puts everything but `index.html`, the manifest and the
//! icons in a directory named after its contents, so those files can be cached
//! for good. A `.br` file is
//! the Brotli form of the file without that suffix.

use std::path::PathBuf;

use bytes::Bytes;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/files.rs"));
}

pub enum Files {
    Embedded,
    Directory(PathBuf),
}

pub struct File {
    pub body: Bytes,
    pub content_type: &'static str,
    pub brotli: bool,
    pub immutable: bool,
}

impl Files {
    /// Whether this program was built with the browser client.
    pub fn embedded_available() -> bool {
        !embedded::FILES.is_empty()
    }

    /// The file for a request path, or `None` when there is none.
    pub async fn get(&self, path: &str) -> Option<File> {
        let name = file_name(path)?;
        for (name, brotli) in [(name.to_string(), false), (format!("{name}.br"), true)] {
            if let Some(body) = self.read(&name).await {
                let name = name.strip_suffix(".br").unwrap_or(&name);
                return Some(File {
                    body,
                    content_type: content_type(name),
                    brotli,
                    immutable: name.contains('/'),
                });
            }
        }
        None
    }

    async fn read(&self, name: &str) -> Option<Bytes> {
        match self {
            Self::Embedded => embedded::FILES
                .iter()
                .find(|(file, _)| *file == name)
                .map(|(_, body)| Bytes::from_static(body)),
            Self::Directory(root) => tokio::fs::read(root.join(name)).await.ok().map(Bytes::from),
        }
    }
}

/// The file a path names. Only plain names are accepted, so a path can never
/// leave the directory.
fn file_name(path: &str) -> Option<&str> {
    let name = path.strip_prefix('/')?;
    if name.is_empty() {
        return Some("index.html");
    }
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    name.split('/').all(plain).then_some(name)
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("webmanifest") => "application/manifest+json",
        Some("ttf") => "font/ttf",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
#[path = "tests/files.rs"]
mod tests;
