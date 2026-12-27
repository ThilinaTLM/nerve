//! The state of the file a tab shows: the daemon's last reply, its
//! revision and what that allows. GPUI-free, so the rules are unit-tested.

use nerve_client::contracts::FilesystemFileResponse;

use super::kind::{FileKind, Typed, file_kind};

/// The file as the daemon last reported it. The unsaved text lives in the
/// editor (`FilePane::draft_text`); this holds what is on disk.
pub struct FileDocument {
    pub response: FilesystemFileResponse,
    pub kind: FileKind,
}

impl FileDocument {
    pub fn new(response: FilesystemFileResponse) -> Self {
        let kind = file_kind(&Typed {
            response_type: response.type_,
            binary: response.binary,
            truncated: response.truncated,
            path: &response.path,
        });
        Self { response, kind }
    }

    /// The revision saves are checked against; only editable text has one.
    pub fn revision(&self) -> Option<&str> {
        self.response.revision.as_deref()
    }

    pub fn editable(&self) -> bool {
        self.response.editable == Some(true) && self.revision().is_some()
    }

    /// Why a text file opens read-only (the web's wording), or `None` when
    /// it is editable or not text.
    pub fn read_only_reason(&self) -> Option<&'static str> {
        if self.editable() || self.response.text.is_none() {
            return None;
        }
        Some(if self.response.truncated {
            "Showing the start of a large file. It is read-only."
        } else if self.response.editable == Some(false) && self.response.revision.is_some() {
            "This file is outside the project or a symbolic link. It is read-only."
        } else {
            "This file is not valid UTF-8 text. It is read-only."
        })
    }
}

/// `1.2 MB`, for the binary and too-large states.
pub fn size_label(bytes: f64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{} B", value as u64)
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
#[path = "tests/document.rs"]
mod tests;
