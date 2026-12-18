//! What to show of streamed argument text, ported from
//! `tools/views/tool-argument-reveal.ts` and `tool-draft-args-preview.ts`.

use serde_json::{Map, Value};

use super::arguments::is_core_tool;
use super::result::{COLLAPSED_LINES, SLIDE_OVERSCAN_LINES};

/// Clamps a reveal length (bytes) of streamed JSON text so the prefix never
/// ends inside a character, an unfinished escape (a dangling `\` or a partial
/// `\uXXXX`), so readers of the partial JSON never show stray escapes.
pub fn json_text_reveal_boundary(text: &str, len: usize) -> usize {
    let mut end = nerve_ui::motion::reveal_boundary(text, len);
    if end == 0 {
        return end;
    }
    let bytes = text.as_bytes();
    // The trailing run of backslashes: an odd run leaves the last one open.
    let mut run_start = end;
    while run_start > 0 && bytes[run_start - 1] == b'\\' {
        run_start -= 1;
    }
    if (end - run_start) % 2 == 1 {
        return run_start;
    }
    // A complete `\u` needs four hex digits before it can be decoded.
    if let Some(unicode_start) = text[..end].rfind("\\u")
        && end - unicode_start < 6
    {
        let mut slashes = 0;
        let mut index = unicode_start + 1;
        while index > 0 && bytes[index - 1] == b'\\' {
            slashes += 1;
            index -= 1;
        }
        // An odd run: the `\u` is a real escape, not an escaped backslash
        // followed by `u`.
        if slashes % 2 == 1 {
            end = unicode_start;
        }
    }
    end
}

/// The revealed prefix of streamed argument text.
pub fn revealed_args(text: &str, revealed_bytes: usize) -> &str {
    &text[..json_text_reveal_boundary(text, revealed_bytes)]
}

/// Keeps the streamed prefix while a draft hands off to its stored call, so a
/// reveal in progress does not restart on a differently serialized object.
#[derive(Debug, Default)]
pub struct ArgumentHandoff {
    text: String,
}

impl ArgumentHandoff {
    /// `live` is the draft's text while it exists; `final_args` the exact
    /// arguments once the call is stored. Returns the text to reveal.
    pub fn update(&mut self, live: Option<&str>, final_args: Option<&Map<String, Value>>) -> &str {
        if let Some(live) = live.filter(|t| !t.is_empty()) {
            self.text = live.to_string();
        }
        if !self.text.is_empty()
            && let Some(args) = final_args
            && let Ok(final_text) = serde_json::to_string(args)
            && final_text.starts_with(&self.text)
        {
            // Exact final arguments can hold a suffix the last live update
            // lacked; a bounded preview never replaces the stream.
            self.text = final_text;
        }
        &self.text
    }
}

fn normalize_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Indents partial JSON: newlines after `{`, `[` and `,`, one level each.
pub fn format_partial_jsonish(text: &str) -> String {
    let mut out = String::new();
    let mut indent = 0usize;
    let mut in_string = false;
    let mut escaping = false;
    let newline = |out: &mut String, indent: usize| {
        let trimmed = out.trim_end().len();
        out.truncate(trimmed);
        out.push('\n');
        out.push_str(&"  ".repeat(indent));
    };
    for c in text.chars() {
        if in_string {
            out.push(c);
            if escaping {
                escaping = false;
            } else if c == '\\' {
                escaping = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '{' | '[' => {
                out.push(c);
                indent += 1;
                newline(&mut out, indent);
            }
            '}' | ']' => {
                indent = indent.saturating_sub(1);
                newline(&mut out, indent);
                out.push(c);
            }
            ',' => {
                out.push(c);
                newline(&mut out, indent);
            }
            ':' => out.push_str(": "),
            ' ' | '\n' | '\r' | '\t' => {}
            _ => out.push(c),
        }
    }
    out.trim_end().to_string()
}

/// The tail of a text: the last `max_chars` characters, the last `max_lines`
/// lines.
fn draft_preview_text(text: &str, max_lines: usize, max_chars: usize) -> Option<String> {
    let normalized = normalize_lines(text);
    let normalized = normalized.trim_end();
    if normalized.is_empty() {
        return None;
    }
    let count = normalized.chars().count();
    let tail: String = if count > max_chars {
        normalized.chars().skip(count - max_chars).collect()
    } else {
        normalized.to_string()
    };
    let lines: Vec<&str> = tail.split('\n').collect();
    Some(lines[lines.len().saturating_sub(max_lines)..].join("\n"))
}

/// A JSON preview of a drafting call's arguments, for tools the catalog does
/// not know (known tools show their own argument body).
pub fn draft_args_preview(
    tool_name: &str,
    args: Option<&Map<String, Value>>,
    text: &str,
) -> Option<String> {
    if is_core_tool(tool_name) {
        return None;
    }
    let max_lines = COLLAPSED_LINES + SLIDE_OVERSCAN_LINES;
    if let Some(args) = args.filter(|a| !a.is_empty()) {
        let pretty = serde_json::to_string_pretty(args).ok()?;
        return draft_preview_text(&pretty, max_lines, 24_000);
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    draft_preview_text(&format_partial_jsonish(trimmed), max_lines, 24_000)
}

#[cfg(test)]
#[path = "tests/reveal.rs"]
mod tests;
