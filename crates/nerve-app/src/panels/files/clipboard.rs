//! The panel's own clipboard (cut and copy of project entries) and its
//! relation to the OS clipboard. Copies also go to the OS as text and, where
//! the platform stores them, as file entries; a paste first decides whether
//! the OS clipboard still holds what we put there.

use std::path::{Path, PathBuf};

use gpui::{App, ClipboardEntry, ClipboardItem, ClipboardString, ExternalPaths};

use crate::files::paths::join_native;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipMode {
    Cut,
    Copy,
}

/// What Cut or Copy took, as project-relative paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppClip {
    pub mode: ClipMode,
    /// `(path, is_dir)`
    pub entries: Vec<(String, bool)>,
    /// The absolute paths, one per line: the text put on the OS clipboard.
    pub text: String,
    pub absolute: Vec<PathBuf>,
}

impl AppClip {
    pub fn new(mode: ClipMode, entries: Vec<(String, bool)>, root: &Path) -> Self {
        let root = root.to_string_lossy();
        let paths: Vec<String> = entries.iter().map(|(p, _)| join_native(&root, p)).collect();
        let text = paths.join("\n");
        let absolute = paths.into_iter().map(PathBuf::from).collect();
        Self {
            mode,
            entries,
            text,
            absolute,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PasteSource {
    /// The entries the panel cut or copied.
    InApp,
    /// Files copied elsewhere (a file manager): copied into the project.
    External(Vec<PathBuf>),
    Nothing,
}

/// Decides what a paste means from the OS clipboard's contents (`os_text`
/// and the file entries `os_paths`) and the panel's own clipboard.
pub fn classify_paste(
    app: Option<&AppClip>,
    os_text: Option<&str>,
    os_paths: &[PathBuf],
) -> PasteSource {
    if let Some(app) = app {
        let same_text = os_text.is_some_and(|t| t == app.text);
        let same_paths = !os_paths.is_empty() && os_paths == app.absolute.as_slice();
        let untouched = os_text.is_none() && os_paths.is_empty();
        if same_text || same_paths || untouched {
            return PasteSource::InApp;
        }
    }
    if os_paths.is_empty() {
        PasteSource::Nothing
    } else {
        PasteSource::External(os_paths.to_vec())
    }
}

/// Puts `clip` on the OS clipboard: its paths as text, and as file entries
/// where the platform supports writing them.
pub fn write_os(clip: &AppClip, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem {
        entries: vec![
            ClipboardEntry::String(ClipboardString::new(clip.text.clone())),
            ClipboardEntry::ExternalPaths(ExternalPaths(clip.absolute.iter().cloned().collect())),
        ],
    });
}

/// The OS clipboard as `(text, file entries)`.
pub fn read_os(cx: &App) -> (Option<String>, Vec<PathBuf>) {
    let Some(item) = cx.read_from_clipboard() else {
        return (None, Vec::new());
    };
    let mut paths = Vec::new();
    let mut text = String::new();
    for entry in item.entries() {
        match entry {
            ClipboardEntry::ExternalPaths(p) => paths.extend(p.paths().iter().cloned()),
            ClipboardEntry::String(s) => text.push_str(&s.text),
            _ => {}
        }
    }
    ((!text.is_empty()).then_some(text), paths)
}

#[cfg(test)]
#[path = "tests/clipboard.rs"]
mod tests;
