//! What a file tab shows: a port of `fileRenderKind` and
//! `defaultFileDisplayMode` (`ui-kit/src/lib/display/file-display.ts`) plus
//! the choice between code, previews and the binary/too-large states from
//! the daemon's `GET /api/filesystem/file` reply. `tests/kind.rs` mirrors
//! `file-display.test.ts` so the two clients stay in step.

use nerve_client::contracts::FilesystemFileResponseType as ResponseType;

/// A format with a rendered view (the web's `FileRenderKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderKind {
    Markdown,
    Mermaid,
    Html,
    Svg,
}

/// Rendered or source, for the kinds that have both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DisplayMode {
    #[default]
    Rendered,
    Source,
}

/// How a file tab presents its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// Text in the code editor (also the Source side of the rendered kinds).
    Code,
    Markdown,
    Mermaid,
    Svg,
    /// Code, with Open in browser.
    Html,
    Image,
    Audio,
    Video,
    Pdf,
    /// Not text and not previewable.
    Binary,
    /// Larger than the daemon reads, and not previewable.
    TooLarge,
}

fn extension(path: &str) -> Option<String> {
    let clean = path.split(['?', '#']).next().unwrap_or("").to_lowercase();
    clean.rfind('.').map(|i| clean[i..].to_string())
}

/// Port of `fileRenderKind`.
pub fn render_kind(path: &str) -> Option<RenderKind> {
    Some(match extension(path)?.as_str() {
        ".md" | ".markdown" | ".mdown" | ".mkd" => RenderKind::Markdown,
        ".mmd" | ".mermaid" => RenderKind::Mermaid,
        ".html" | ".htm" => RenderKind::Html,
        ".svg" => RenderKind::Svg,
        _ => return None,
    })
}

/// Whether the path's kind has both a rendered and a source view (Markdown,
/// Mermaid and SVG; HTML is code with Open in browser).
pub fn has_rendered_view(path: &str) -> bool {
    matches!(
        render_kind(path),
        Some(RenderKind::Markdown | RenderKind::Mermaid | RenderKind::Svg)
    )
}

/// A previewable media type by extension (the daemon's
/// `MEDIA_MIME_BY_EXTENSION`, which also serves `/api/filesystem/media`).
pub fn media_kind(path: &str) -> Option<FileKind> {
    Some(match extension(path)?.as_str() {
        ".png" | ".jpg" | ".jpeg" | ".gif" | ".webp" | ".bmp" | ".avif" => FileKind::Image,
        ".mp4" | ".m4v" | ".webm" | ".ogv" | ".mov" | ".mkv" => FileKind::Video,
        ".mp3" | ".wav" | ".ogg" | ".oga" | ".opus" | ".m4a" | ".aac" | ".flac" | ".weba" => {
            FileKind::Audio
        }
        ".pdf" => FileKind::Pdf,
        _ => return None,
    })
}

/// Port of `isRenderedContentEmpty`: rendering `text` would show nothing.
pub fn is_rendered_content_empty(kind: RenderKind, text: &str) -> bool {
    match kind {
        RenderKind::Markdown => {
            let body = strip_front_matter(text);
            strip_html_comments(body).trim().is_empty()
        }
        RenderKind::Mermaid => text
            .lines()
            .filter(|l| !l.trim_start().starts_with("%%"))
            .all(|l| l.trim().is_empty()),
        RenderKind::Html | RenderKind::Svg => text.trim().is_empty(),
    }
}

/// Drops a leading `---` … `---` (or `...`) block.
fn strip_front_matter(text: &str) -> &str {
    let rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(after) = rest
        .strip_prefix("---\r\n")
        .or_else(|| rest.strip_prefix("---\n"))
    else {
        return text;
    };
    let mut offset = 0;
    for line in after.split_inclusive('\n') {
        let end = offset + line.len();
        if matches!(line.trim_end(), "---" | "...") && offset > 0 {
            return &after[end..];
        }
        offset = end;
    }
    text
}

/// Drops `<!-- … -->`, including an unterminated comment to the end.
fn strip_html_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start + 4..].find("-->") {
            Some(end) => rest = &rest[start + 4 + end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Port of `defaultFileDisplayMode`, plus the proposal's rule that a targeted
/// line opens the source. `text` is `None` while it is unknown.
pub fn default_display_mode(path: &str, text: Option<&str>, line: Option<u32>) -> DisplayMode {
    if line.is_some() {
        return DisplayMode::Source;
    }
    match render_kind(path) {
        Some(kind @ (RenderKind::Markdown | RenderKind::Mermaid | RenderKind::Svg)) => {
            if text.is_some_and(|t| is_rendered_content_empty(kind, t)) {
                DisplayMode::Source
            } else {
                DisplayMode::Rendered
            }
        }
        _ => DisplayMode::Source,
    }
}

/// The facts of a `GET /api/filesystem/file` reply the kind depends on.
pub struct Typed<'a> {
    pub response_type: ResponseType,
    pub binary: bool,
    pub truncated: bool,
    pub path: &'a str,
}

/// Chooses the view of a file. The daemon types text, images, audio and
/// video; a PDF (and an image over the daemon's inline limit) arrives as
/// `binary`, so the extension finishes the job.
pub fn file_kind(file: &Typed) -> FileKind {
    match file.response_type {
        ResponseType::Image => return FileKind::Image,
        ResponseType::Video => return FileKind::Video,
        ResponseType::Audio => return FileKind::Audio,
        ResponseType::Binary => {
            return media_kind(file.path).unwrap_or(if file.truncated {
                FileKind::TooLarge
            } else {
                FileKind::Binary
            });
        }
        ResponseType::Text => {}
    }
    if file.binary {
        return FileKind::Binary;
    }
    match render_kind(file.path) {
        Some(RenderKind::Markdown) => FileKind::Markdown,
        Some(RenderKind::Mermaid) => FileKind::Mermaid,
        Some(RenderKind::Svg) => FileKind::Svg,
        Some(RenderKind::Html) => FileKind::Html,
        None => FileKind::Code,
    }
}

#[cfg(test)]
#[path = "tests/kind.rs"]
mod tests;
