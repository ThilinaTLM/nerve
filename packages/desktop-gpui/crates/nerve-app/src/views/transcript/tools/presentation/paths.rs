//! Path and text helpers of the tool presentation, ported from
//! `ui-kit/src/lib/display/path-links.ts` and `text-preview.ts`.

fn is_windows_drive_root(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
}

fn is_windows_drive_prefix(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn is_windows_like(path: &str) -> bool {
    is_windows_drive_root(path) || path.starts_with("\\\\") || path.starts_with("//")
}

fn preferred_separator(base: &str) -> char {
    if is_windows_like(base) && base.contains('\\') {
        '\\'
    } else {
        '/'
    }
}

fn is_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

fn root_length(path: &str) -> usize {
    if is_windows_drive_root(path) {
        return 3;
    }
    if path.starts_with("\\\\") || path.starts_with("//") {
        // `server/share` after the two leading separators.
        let rest = &path[2..];
        let mut parts = rest.splitn(3, is_separator);
        if let (Some(server), Some(share)) = (parts.next(), parts.next())
            && !server.is_empty()
            && !share.is_empty()
        {
            return 2 + server.len() + 1 + share.len();
        }
    }
    usize::from(path.starts_with('/'))
}

fn trim_trailing_separators(path: &str) -> &str {
    let root = root_length(path);
    let mut end = path.len();
    while end > root && path[..end].ends_with(is_separator) {
        end -= 1;
    }
    &path[..end]
}

pub fn is_absolute_local_path(path: &str) -> bool {
    let value = path.trim();
    value.starts_with('/') || is_windows_drive_root(value) || value.starts_with("\\\\")
}

pub fn normalize_path_for_compare(path: &str) -> String {
    let mut value = path.trim().replace('\\', "/");
    let unc = value.starts_with("//");
    while value.contains("//") {
        value = value.replace("//", "/");
    }
    if unc && !value.starts_with("//") {
        value.insert(0, '/');
    }
    let mut value = trim_trailing_separators(&value).to_string();
    let b = value.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'/')
    {
        let lower = value[..1].to_ascii_lowercase();
        value.replace_range(..1, &lower);
    }
    value
}

pub fn join_local_path(base: &str, child: &str) -> String {
    let child = child.trim();
    if is_absolute_local_path(child) {
        return child.to_string();
    }
    let sep = preferred_separator(base);
    let normalized_child: String = {
        let mut out = String::new();
        let mut in_run = false;
        for c in child.chars() {
            if is_separator(c) {
                if !in_run {
                    out.push(sep);
                }
                in_run = true;
            } else {
                in_run = false;
                out.push(c);
            }
        }
        out
    };
    let trimmed_base = trim_trailing_separators(base.trim());
    if trimmed_base.is_empty() || trimmed_base == "." {
        return normalized_child;
    }
    if normalized_child.is_empty() {
        return trimmed_base.to_string();
    }
    let join = if trimmed_base.ends_with(is_separator) || is_windows_drive_prefix(trimmed_base) {
        ""
    } else {
        &sep.to_string()
    };
    format!(
        "{trimmed_base}{join}{}",
        normalized_child.trim_start_matches(is_separator)
    )
}

/// `path` relative to `cwd` for display; the path itself (with `/`
/// separators) when it lies outside.
pub fn relative_path_for_display(path: &str, cwd: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let normalized_path = normalize_path_for_compare(path);
    let normalized_cwd = normalize_path_for_compare(cwd);
    if is_absolute_local_path(path) != is_absolute_local_path(cwd) {
        return Some(path.replace('\\', "/"));
    }
    let windows = is_windows_like(&normalized_path) || is_windows_like(&normalized_cwd);
    let (compare_path, compare_cwd) = if windows {
        (
            normalized_path.to_lowercase(),
            normalized_cwd.to_lowercase(),
        )
    } else {
        (normalized_path.clone(), normalized_cwd.clone())
    };
    if compare_path == compare_cwd {
        return Some(".".to_string());
    }
    let prefix = if compare_cwd.ends_with('/') {
        compare_cwd
    } else {
        format!("{compare_cwd}/")
    };
    if compare_path.starts_with(&prefix) {
        // Lower-casing may change byte lengths; the prefix is ASCII-safe in
        // practice, so cut by characters.
        let skip = prefix.chars().count();
        return Some(normalized_path.chars().skip(skip).collect());
    }
    Some(path.replace('\\', "/"))
}

pub fn resolve_display_path(path: &str, cwd: &str) -> Option<String> {
    let clean = path.trim();
    if clean.is_empty() {
        return None;
    }
    if is_absolute_local_path(clean) {
        return Some(clean.to_string());
    }
    // `.` is the base itself (the web would append `/.`).
    if clean == "." {
        return Some(trim_trailing_separators(cwd.trim()).to_string()).filter(|c| !c.is_empty());
    }
    Some(join_local_path(cwd, clean))
}

pub fn basename(path: &str) -> &str {
    match path.rsplit(['/', '\\']).next() {
        Some(name) if !name.is_empty() => name,
        _ => path,
    }
}

/// Result of [`trim_text_preview`].
pub struct TrimmedText {
    pub text: String,
    pub trimmed: bool,
}

/// Keeps the first `head_lines` and last `tail_lines` lines (a marker between)
/// and then at most `max_chars` characters (`trimTextPreview`).
pub fn trim_text_preview(
    input: &str,
    head_lines: usize,
    tail_lines: usize,
    max_chars: usize,
) -> TrimmedText {
    let marker = |lines: usize, chars: usize| -> String {
        if lines > 0 && chars > 0 {
            format!(
                "… {} lines / {} chars omitted …",
                thousands(lines),
                thousands(chars)
            )
        } else if lines > 0 {
            format!("… {} lines omitted …", thousands(lines))
        } else {
            format!("… {} chars omitted …", thousands(chars))
        }
    };
    let mut text = input.to_string();
    let mut omitted_lines = 0;
    let mut omitted_chars = 0;
    let lines: Vec<&str> = input.split('\n').collect();
    let budget = head_lines + tail_lines;
    if budget > 0 && lines.len() > budget {
        omitted_lines = lines.len() - budget;
        omitted_chars = lines[head_lines..lines.len() - tail_lines]
            .join("\n")
            .chars()
            .count();
        let mut parts: Vec<String> = lines[..head_lines].iter().map(|l| l.to_string()).collect();
        parts.push(marker(omitted_lines, omitted_chars));
        parts.extend(
            lines[lines.len() - tail_lines..]
                .iter()
                .map(|l| l.to_string()),
        );
        text = parts.join("\n");
    }
    let count = text.chars().count();
    if max_chars > 0 && count > max_chars {
        omitted_chars += count - max_chars;
        let marker_text = marker(omitted_lines, omitted_chars);
        let budget = max_chars.saturating_sub(marker_text.chars().count() + 2);
        let head_chars = (budget as f64 * 0.72).ceil() as usize;
        let tail_chars = budget.saturating_sub(head_chars);
        let chars: Vec<char> = text.chars().collect();
        let head: String = chars[..head_chars.min(chars.len())].iter().collect();
        let tail: String = if tail_chars > 0 {
            chars[chars.len().saturating_sub(tail_chars)..]
                .iter()
                .collect()
        } else {
            String::new()
        };
        text = [head, marker_text, tail]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    let trimmed = text != input;
    TrimmedText { text, trimmed }
}

/// `1234` → `1,234`.
pub fn thousands(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
#[path = "tests/paths.rs"]
mod tests;
