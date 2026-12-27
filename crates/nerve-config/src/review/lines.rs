//! One thing a reviewed item can do, and the comparison with what was approved last time.
//! Port of `review-lines.ts`.

use std::collections::HashSet;

use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// At most 32 UTF-16 units.
    pub short: String,
    pub broad: bool,
}

const SHORT_MAX: usize = 32;

/// Cut to `max` UTF-16 units, the last one an ellipsis.
pub fn clamp(text: &str, max: usize) -> String {
    if text.encode_utf16().count() <= max {
        return text.to_owned();
    }
    let mut used = 0;
    let kept: String = text
        .chars()
        .take_while(|c| {
            used += c.len_utf16();
            used < max
        })
        .collect();
    format!("{}…", kept.trim_end())
}

/// A sentence for a list row: no code quotes, cut at a colon, no "without asking" tail.
fn short_of(text: &str) -> String {
    let head = text.split(": ").next().unwrap_or(text).replace('`', "");
    let head = head.strip_suffix(" without asking").unwrap_or(&head);
    clamp(head.strip_suffix('.').unwrap_or(head).trim(), SHORT_MAX)
}

/// A line whose short form is the sentence itself, shortened.
pub fn line(text: impl Into<String>, broad: bool, short: Option<&str>) -> Line {
    let text = text.into();
    let short = short.map_or_else(|| short_of(&text), |short| clamp(short, SHORT_MAX));
    Line { text, short, broad }
}

/// Quotes a name or command; a backtick cannot appear inside a code span.
pub fn code(value: &str) -> String {
    format!("`{}`", value.replace('`', "'"))
}

pub fn code_list<S: AsRef<str>>(values: &[S]) -> String {
    const LIMIT: usize = 4;
    let shown: Vec<String> = values
        .iter()
        .take(LIMIT)
        .map(|v| code(v.as_ref()))
        .collect();
    let shown = shown.join(", ");
    match values.len().checked_sub(LIMIT) {
        Some(more) if more > 0 => format!("{shown} and {more} more"),
        _ => shown,
    }
}

/// Review items: broad ones first, each `new` when the last decision did not contain it.
pub(super) fn to_items(lines: &[Line], approved: Option<&[String]>) -> Vec<Value> {
    let known: Option<HashSet<&str>> =
        approved.map(|items| items.iter().map(String::as_str).collect());
    let mut seen = HashSet::new();
    let unique: Vec<&Line> = lines
        .iter()
        .filter(|line| seen.insert(line.text.as_str()))
        .collect();
    let broad = unique.iter().filter(|line| line.broad);
    broad
        .chain(unique.iter().filter(|line| !line.broad))
        .map(|line| {
            let new = known
                .as_ref()
                .is_some_and(|known| !known.contains(line.text.as_str()));
            json!({"text": line.text, "short": line.short, "broad": line.broad, "new": new})
        })
        .collect()
}
