//! The limits of a run. Docs and rules state them as `{{limit:<name>}}`; the values
//! come from the code that enforces them (extensions declare theirs in the manifest).

use std::collections::BTreeMap;

pub const SCRIPT_MEMORY_BYTES: usize = 256 * 1024 * 1024;
pub const SCRIPT_OUTPUT_BYTES: usize = 256 * 1024;
pub const SCRIPT_MAX_SDK_CALLS: u32 = 200;
/// Printed values: a string inside a structure, an array, and one value's text.
pub const PRINT_STRING_CHARS: usize = 2000;
pub const PRINT_ROWS: usize = 100;
pub const PRINT_VALUE_CHARS: usize = 8 * 1024;
/// A table cell, and the files an edit result lists when printed.
pub const PRINT_CELL_CHARS: usize = 300;
pub const PRINT_EDIT_FILES: usize = 20;
pub const SCRIPT_EDIT_MAX_FILES: usize = 500;
pub const SCRIPT_EDIT_MAX_BYTES: usize = 20 * 1024 * 1024;
/// The diff an edit returns; a longer one is saved as an artifact.
pub const SCRIPT_EDIT_DIFF_BYTES: usize = 8 * 1024;
/// Rows with nested objects become a table only up to this many columns.
pub const PRINT_NESTED_COLUMNS: usize = 12;

/// The runtime's own limits by name.
const LIMIT_BYTES: [(&str, u64); 9] = [
    ("files.read", 20 * 1024 * 1024),
    ("files.write", 20 * 1024 * 1024),
    ("attachments", 100 * 1024 * 1024),
    ("web.fetch", 8 * 1024 * 1024),
    ("script.memory", SCRIPT_MEMORY_BYTES as u64),
    ("script.output", SCRIPT_OUTPUT_BYTES as u64),
    ("edit.bytes", SCRIPT_EDIT_MAX_BYTES as u64),
    ("edit.diff", SCRIPT_EDIT_DIFF_BYTES as u64),
    ("print.value", PRINT_VALUE_CHARS as u64),
];

fn format_bytes(bytes: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    if bytes >= MIB && bytes.is_multiple_of(MIB) {
        format!("{} MiB", bytes / MIB)
    } else if bytes >= 1024 && bytes.is_multiple_of(1024) {
        format!("{} KiB", bytes / 1024)
    } else {
        format!("{bytes} bytes")
    }
}

/// Fills `{{limit:name}}` placeholders; an unknown name fails so a typo cannot ship.
pub fn render_limits(text: &str, limits: &BTreeMap<String, u64>) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{limit:") {
        let after = &rest[start + 8..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
            .unwrap_or(after.len());
        if end == 0 || !after[end..].starts_with("}}") {
            out.push_str(&rest[..start + 8]);
            rest = after;
            continue;
        }
        let name = &after[..end];
        let bytes = LIMIT_BYTES
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, bytes)| *bytes)
            .or_else(|| limits.get(name).copied())
            .ok_or_else(|| format!("Unknown limit '{name}'."))?;
        out.push_str(&rest[..start]);
        out.push_str(&format_bytes(bytes));
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}
