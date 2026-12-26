//! Cutting text to what a model or a client shows, counted as the TypeScript code counts:
//! bytes of UTF-8, lengths in UTF-16 units.

use nerve_compat::utf16;
use serde::Serialize;

pub const DEFAULT_MAX_LINES: usize = 2000;
pub const DEFAULT_MAX_BYTES: usize = 50 * 1024;
pub const FILE_OUTPUT_MAX_LINE_CHARS: usize = 4096;
/// `Number.MAX_SAFE_INTEGER`: "no limit" where the recorded limit is shown.
pub const MAX_SAFE_INTEGER: usize = (1 << 53) - 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Head,
    Tail,
    Line,
    HeadTail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Truncation {
    pub text: String,
    pub omitted_lines: usize,
    pub omitted_bytes: usize,
    pub partial_line: bool,
}

impl Truncation {
    pub fn truncated(&self) -> bool {
        self.omitted_lines > 0 || self.omitted_bytes > 0
    }
}

/// The longest prefix of `text` with at most `max` bytes that keeps characters whole.
fn utf8_prefix(text: &str, max: usize) -> &str {
    &text[..text.floor_char_boundary(max)]
}

/// Keeps the first lines. A single line over the byte limit is cut.
pub fn truncate_head(input: &str, max_lines: usize, max_bytes: usize) -> Truncation {
    let lines: Vec<&str> = input.split('\n').collect();
    let mut selected = lines.len().min(max_lines);
    let mut omitted_lines = lines.len() - selected;
    let mut omitted_bytes = 0;
    let mut bytes: usize =
        lines[..selected].iter().map(|l| l.len()).sum::<usize>() + selected.saturating_sub(1);
    while bytes > max_bytes && selected > 1 {
        selected -= 1;
        omitted_lines += 1;
        omitted_bytes += lines[selected].len() + 1;
        bytes -= lines[selected].len() + 1;
    }
    let mut text = lines[..selected].join("\n");
    let mut partial_line = false;
    if text.len() > max_bytes {
        let kept = utf8_prefix(&text, max_bytes).len();
        omitted_bytes += text.len() - kept;
        text.truncate(kept);
        partial_line = true;
    }
    Truncation {
        text,
        omitted_lines,
        omitted_bytes,
        partial_line,
    }
}

/// Keeps the last lines.
pub fn truncate_tail(input: &str, max_lines: usize, max_bytes: usize) -> Truncation {
    let lines: Vec<&str> = input.split('\n').collect();
    let mut first = lines.len().saturating_sub(max_lines);
    let mut omitted_lines = first;
    let mut omitted_bytes = 0;
    let mut bytes: usize = lines[first..].iter().map(|l| l.len()).sum::<usize>()
        + (lines.len() - first).saturating_sub(1);
    while bytes > max_bytes && first < lines.len() {
        omitted_lines += 1;
        omitted_bytes += lines[first].len() + 1;
        bytes = bytes.saturating_sub(lines[first].len() + 1);
        first += 1;
    }
    let mut text = lines[first..].join("\n");
    if text.len() > max_bytes {
        let kept = String::from_utf8_lossy(&text.as_bytes()[text.len() - max_bytes..]).into_owned();
        omitted_bytes += text.len().saturating_sub(kept.len());
        text = kept;
    }
    Truncation {
        text,
        omitted_lines,
        omitted_bytes,
        partial_line: false,
    }
}

/// Cuts one line to `max_chars` UTF-16 units and says how many were dropped.
pub fn truncate_line(input: &str, max_chars: usize) -> (String, Option<usize>) {
    let length = utf16::len(input);
    if length <= max_chars {
        return (input.to_owned(), None);
    }
    let kept = utf16::slice(input, 0, Some(max_chars as i64));
    let omitted = utf16::slice(input, max_chars as i64, None);
    let text = format!("{kept}…[truncated {} chars]", length - max_chars);
    (text, Some(omitted.len()))
}

/// The lines of `text`, without the empty one after a final newline.
pub fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .collect()
}

pub fn count_lines(text: &str) -> usize {
    split_lines(text).len()
}

/// The result of [`bound_text`]. Serialized, it is the `truncation` detail of a tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundedText {
    #[serde(skip)]
    pub text: String,
    pub truncated: bool,
    pub omitted_lines: usize,
    pub omitted_bytes: usize,
    pub omitted_chars: usize,
    pub truncated_lines: usize,
    pub direction: Direction,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub partial_line: bool,
    pub max_bytes: usize,
    pub max_lines: usize,
    pub max_line_chars: usize,
    pub original_bytes: usize,
    pub original_chars: usize,
    pub original_lines: usize,
    pub displayed_bytes: usize,
    pub displayed_chars: usize,
    pub displayed_lines: usize,
}

/// Cuts to a number of lines, each line to a number of characters, then to bytes. A limit
/// of zero means the default.
pub fn bound_text(
    input: &str,
    max_bytes: usize,
    max_lines: usize,
    max_line_chars: usize,
) -> BoundedText {
    let or = |value, fallback| if value == 0 { fallback } else { value };
    let max_lines = or(max_lines, DEFAULT_MAX_LINES);
    let max_bytes = or(max_bytes, DEFAULT_MAX_BYTES);
    let max_line_chars = or(max_line_chars, FILE_OUTPUT_MAX_LINE_CHARS);
    let lines = split_lines(input);
    let selected = &lines[..lines.len().min(max_lines)];
    let mut omitted_lines = lines.len() - selected.len();
    let mut omitted_bytes = 0;
    if omitted_lines > 0 {
        omitted_bytes = lines[max_lines..].join("\n").len() + 1;
    }
    let mut truncated_lines = 0;
    let bounded: Vec<String> = selected
        .iter()
        .map(|line| {
            let (text, cut) = truncate_line(line, max_line_chars);
            if let Some(bytes) = cut {
                truncated_lines += 1;
                omitted_bytes += bytes;
            }
            text
        })
        .collect();
    let head = truncate_head(&bounded.join("\n"), usize::MAX, max_bytes);
    omitted_lines += head.omitted_lines;
    omitted_bytes += head.omitted_bytes;
    let original_chars = utf16::len(input);
    let displayed_chars = utf16::len(&head.text);
    let line_only =
        truncated_lines > 0 && omitted_lines == 0 && head.omitted_bytes == 0 && !head.partial_line;
    BoundedText {
        truncated: omitted_lines > 0 || omitted_bytes > 0 || truncated_lines > 0,
        omitted_lines,
        omitted_bytes,
        omitted_chars: original_chars.saturating_sub(displayed_chars),
        truncated_lines,
        direction: if line_only {
            Direction::Line
        } else {
            Direction::Head
        },
        partial_line: head.partial_line,
        max_bytes,
        max_lines,
        max_line_chars,
        original_bytes: input.len(),
        original_chars,
        original_lines: lines.len(),
        displayed_bytes: head.text.len(),
        displayed_chars,
        displayed_lines: count_lines(&head.text),
        text: head.text,
    }
}
