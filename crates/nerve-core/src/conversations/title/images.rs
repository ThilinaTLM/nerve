//! Recognizes image references without reading files or resolving URLs.

use super::js::{self, js};

/// Stands for an image in a derived title.
pub(crate) const IMAGE: &str = "\u{E002}";

const EXTENSIONS: [&str; 11] = [
    "png", "jpeg", "jpg", "gif", "webp", "svg", "bmp", "avif", "heic", "tiff", "tif",
];

fn replace_spans(text: &str, replacement: &str, spans: &[(usize, usize)]) -> String {
    let mut result = String::with_capacity(text.len());
    let mut cursor = 0;
    for &(start, end) in spans {
        result.push_str(&text[cursor..start]);
        result.push_str(replacement);
        cursor = end;
    }
    result.push_str(&text[cursor..]);
    result
}

fn markdown_images(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    let mut destination = false;
    let mut chars = text.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        let next = chars.peek().map(|&(_, c)| c);
        if c == '\n' {
            start = None;
            destination = false;
        } else if let Some(from) = start {
            if !destination && c == ']' {
                if next == Some('(') {
                    destination = true;
                    chars.next();
                } else {
                    start = None;
                }
            } else if destination && c == ')' {
                spans.push((from, index + 1));
                start = None;
                destination = false;
            }
        } else if c == '!' && next == Some('[') {
            start = Some(index);
            chars.next();
        }
    }
    spans
}

fn is_boundary(c: char, suffix: bool) -> bool {
    nerve_compat::text::is_whitespace(c) || "<>`\"'(),;!".contains(c) || (!suffix && c == '?')
}

/// The end of an image extension after the dot at `dot`.
fn extension_end(text: &str, dot: usize) -> Option<usize> {
    let head: Vec<(usize, char)> = text[dot + 1..].char_indices().take(4).collect();
    let lower: String = head
        .iter()
        .map(|&(_, c)| {
            if c == 'ſ' {
                's'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    let found = EXTENSIONS.iter().find(|e| lower.starts_with(*e))?;
    let (at, c) = head[found.len() - 1];
    Some(dot + 1 + at + c.len_utf8())
}

fn image_paths(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut index = 0;
    while let Some(c) = text[index..].chars().next() {
        if is_boundary(c, false) {
            index += c.len_utf8();
            continue;
        }
        let start = index;
        // The rightmost qualifying extension of the token.
        let mut end = None;
        while let Some(c) = text[index..].chars().next() {
            if is_boundary(c, false) {
                break;
            }
            if c == '.'
                && let Some(candidate) = extension_end(text, index)
            {
                end = Some(candidate);
            }
            index += c.len_utf8();
        }
        let Some(mut end) = end else { continue };
        if text[end..].starts_with(['?', '#']) {
            index = end + 1;
            while let Some(c) = text[index..].chars().next() {
                if is_boundary(c, true) {
                    break;
                }
                index += c.len_utf8();
            }
            end = index;
        }
        spans.push((start, end));
    }
    spans
}

pub(crate) fn replace_images(text: &str, replacement: &str) -> String {
    let without = replace_spans(text, replacement, &markdown_images(text));
    replace_spans(&without, replacement, &image_paths(&without))
}

pub(crate) fn has_image(text: &str) -> bool {
    replace_images(text, "") != text
}

js!(LEADING, r"^(?:\s*\uE002)+\s*(.+)$", "u");
js!(TRAILING, r"([.!?])\s*\uE002$", "u");

pub(crate) fn normalize_images(input: &str) -> String {
    let text = replace_images(input, IMAGE);
    let text = js::replace(&LEADING, &text, &format!("$1 {IMAGE}"));
    let text = js::replace_with(&TRAILING, &text, |found| {
        format!(" {IMAGE}{}", found.get(1).unwrap_or_default())
    });
    // Only the first marker stays.
    let mut parts = text.split(IMAGE);
    let mut result = parts.next().unwrap_or_default().to_owned();
    if let Some(second) = parts.next() {
        result.push_str(IMAGE);
        result.push_str(second);
        for part in parts {
            result.push(' ');
            result.push_str(part);
        }
    }
    result
}
