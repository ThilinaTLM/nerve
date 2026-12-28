//! Which names a new project entry or folder may have.

/// Whether `name` can be one new path segment. On Windows this also refuses what
/// would name another place or thing: a drive prefix or stream (`:`), a device
/// name, and a trailing dot or space, which the system drops.
pub fn is_new_segment(name: &str, windows: bool) -> bool {
    if matches!(name, "" | "." | "..") || name.contains(['/', '\\', '\0']) {
        return false;
    }
    !windows
        || !(name.contains(['<', '>', ':', '"', '|', '?', '*'])
            || name.chars().any(|c| (c as u32) < 32)
            || name.ends_with(['.', ' '])
            || is_device_name(name))
}

/// `NUL`, also as `nul.txt` or `nul .txt`.
fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end_matches(' ').to_lowercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            let mut digits = rest.chars();
            matches!(digits.next(), Some('0'..='9' | '¹' | '²' | '³')) && digits.next().is_none()
        })
    };
    ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&stem.as_str())
        || numbered("com")
        || numbered("lpt")
}

#[cfg(test)]
#[path = "tests/names.rs"]
mod tests;
