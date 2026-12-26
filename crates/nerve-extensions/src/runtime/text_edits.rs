//! The edit operations of `files.edit` and `artifacts.edit`: pure functions over text
//! whose line endings are `\n`. Edits apply in list order, each to the previous result.

use super::{failed, invalid};
use crate::quick::SdkError;
use nerve_compat::{text, utf16};
use serde_json::Value;

const MAX_LISTED: usize = 5;
const MAX_SNIPPET: usize = 80;

#[derive(Clone, Debug)]
pub(super) enum TextEdit {
    Exact {
        old: String,
        new: String,
        all: bool,
    },
    Regex {
        source: String,
        flags: String,
        replacement: String,
        all: bool,
    },
    Range {
        from: String,
        to: String,
        /// `through` (the end anchor is replaced) versus `upTo` (it is kept).
        inclusive: bool,
        new: String,
    },
    Insert {
        anchor: String,
        before: bool,
        text: String,
    },
    /// The whole new text, computed by a script's `transform`.
    Whole {
        text: String,
    },
}

impl TextEdit {
    /// The text an edit looks for, for the authorization record.
    pub fn needle(&self) -> String {
        match self {
            Self::Exact { old, .. } => old.clone(),
            Self::Regex { source, flags, .. } => format!("/{source}/{flags}"),
            Self::Range { from, .. } => from.clone(),
            Self::Insert { anchor, .. } => anchor.clone(),
            Self::Whole { .. } => "(whole file)".to_string(),
        }
    }

    /// The text an edit writes.
    pub fn replacement(&self) -> &str {
        match self {
            Self::Exact { new, .. } | Self::Range { new, .. } => new,
            Self::Regex { replacement, .. } => replacement,
            Self::Insert { text, .. } | Self::Whole { text } => text,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct ParsedEdit {
    pub index: usize,
    pub edit: TextEdit,
    /// Exact number of matches expected; only with `all`.
    pub count: Option<u64>,
}

const SHAPES: [(&str, &[&str]); 5] = [
    ("oldText", &["oldText", "newText", "all", "count"]),
    (
        "pattern",
        &["pattern", "flags", "replacement", "all", "count"],
    ),
    ("from", &["from", "through", "upTo", "newText"]),
    ("insertBefore", &["insertBefore", "text"]),
    ("insertAfter", &["insertAfter", "text"]),
];

const SHAPE_HINT: &str = "{ oldText, newText, all?, count? }, { pattern, replacement, flags?, all?, count? }, { from, through | upTo, newText? } or { insertBefore | insertAfter, text }";

pub(super) fn normalize(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\r', "\n")
}

/// Validates one edit; `target_fields` are the extra keys the caller handles.
pub(super) fn parse_edit(
    raw: &Value,
    index: usize,
    target_fields: &[&str],
) -> Result<ParsedEdit, SdkError> {
    let label = format!("edits[{index}]");
    let Some(record) = raw.as_object() else {
        return Err(invalid(format!("{label} must be an object: {SHAPE_HINT}.")));
    };
    let shapes: Vec<_> = SHAPES
        .iter()
        .filter(|(key, _)| record.contains_key(*key))
        .collect();
    let [(shape, fields)] = shapes[..] else {
        return Err(invalid(format!(
            "{label} must have exactly one of oldText, pattern, from, insertBefore or insertAfter: {SHAPE_HINT}."
        )));
    };
    let mut allowed: Vec<&str> = fields.to_vec();
    allowed.extend(target_fields);
    let unknown: Vec<&str> = record
        .keys()
        .map(String::as_str)
        .filter(|key| !allowed.contains(key))
        .collect();
    if !unknown.is_empty() {
        let plural = if unknown.len() == 1 { "" } else { "s" };
        return Err(invalid(format!(
            "{label} has unknown field{plural} {}; this edit takes {}.",
            unknown.join(", "),
            allowed.join(", ")
        )));
    }
    let text = |key: &str| match record.get(key).and_then(Value::as_str) {
        Some(value) => Ok(normalize(value)),
        None => Err(invalid(format!("{label}.{key} must be a string."))),
    };
    let non_empty = |key: &str| match record.get(key).and_then(Value::as_str) {
        Some(value) if !value.is_empty() => Ok(normalize(value)),
        _ => Err(invalid(format!(
            "{label}.{key} must be a non-empty string."
        ))),
    };
    let all = match record.get("all") {
        None => false,
        Some(Value::Bool(all)) => *all,
        Some(_) => return Err(invalid(format!("{label}.all must be a boolean."))),
    };
    // A regular expression's `g` flag means what it says: every match.
    let all = all
        || (*shape == "pattern"
            && record
                .get("flags")
                .and_then(Value::as_str)
                .is_some_and(|f| f.contains('g')));
    let count = match record.get("count") {
        None => None,
        Some(_) if !all => {
            return Err(invalid(format!(
                "{label}.count needs all: true (or a g flag); without it the edit must match exactly once."
            )));
        }
        Some(count) => match count.as_f64() {
            Some(n) if n.fract() == 0.0 && n >= 1.0 => Some(n as u64),
            _ => {
                return Err(invalid(format!(
                    "{label}.count must be a positive integer."
                )));
            }
        },
    };
    let edit = match *shape {
        "oldText" => {
            let old = non_empty("oldText")?;
            let new = text("newText")?;
            if old == new {
                return Err(invalid(format!("{label}: oldText equals newText.")));
            }
            TextEdit::Exact { old, new, all }
        }
        "pattern" => {
            let source = non_empty("pattern")?;
            let flags = match record.get("flags") {
                None => Some(""),
                Some(flags) => flags.as_str(),
            };
            let Some(flags) = flags.filter(|f| f.chars().all(|c| "dimsuvgy".contains(c))) else {
                return Err(invalid(format!(
                    "{label}.flags must use only d, i, m, s, u or v."
                )));
            };
            let flags: String = flags.chars().filter(|c| !"gy".contains(*c)).collect();
            nerve_sandbox::regex_replace("", &source, &flags, "", false).map_err(|error| {
                invalid(format!(
                    "{label}.pattern is not a valid regular expression: {error}"
                ))
            })?;
            let replacement = text("replacement")?;
            TextEdit::Regex {
                source,
                flags,
                replacement,
                all,
            }
        }
        "from" => {
            let inclusive = record.contains_key("through");
            if inclusive == record.contains_key("upTo") {
                return Err(invalid(format!(
                    "{label} needs exactly one of through (replaces the end anchor too) or upTo (keeps it)."
                )));
            }
            TextEdit::Range {
                from: non_empty("from")?,
                to: non_empty(if inclusive { "through" } else { "upTo" })?,
                inclusive,
                // Omitted: the range is deleted.
                new: if record.contains_key("newText") {
                    text("newText")?
                } else {
                    String::new()
                },
            }
        }
        key => TextEdit::Insert {
            anchor: non_empty(key)?,
            before: key == "insertBefore",
            text: text("text")?,
        },
    };
    Ok(ParsedEdit { index, edit, count })
}

fn match_offsets(content: &str, needle: &str) -> Vec<usize> {
    let step = needle.chars().next().map_or(1, char::len_utf8);
    let mut matches = Vec::new();
    let mut from = 0;
    while let Some(at) = content.get(from..).and_then(|rest| rest.find(needle)) {
        matches.push(from + at);
        from += at + step;
    }
    matches
}

fn line_at(content: &str, offset: usize) -> usize {
    let before = &content.as_bytes()[..offset.min(content.len())];
    1 + before.iter().filter(|byte| **byte == b'\n').count()
}

fn snippet(line: &str) -> String {
    let line = text::trim(line);
    if utf16::len(line) > MAX_SNIPPET {
        format!("{}…", utf16::slice(line, 0, Some(MAX_SNIPPET as i64)))
    } else {
        line.to_owned()
    }
}

fn ambiguous_message(content: &str, matches: &[usize], index: usize, field: &str) -> String {
    let lines: Vec<&str> = content.split('\n').collect();
    let found: Vec<(usize, String, String, String)> = matches
        .iter()
        .map(|&offset| {
            let number = line_at(content, offset);
            let first = |lines: &mut dyn Iterator<Item = &&str>| {
                lines
                    .map(|line| snippet(line))
                    .find(|text| !text.is_empty())
                    .unwrap_or_default()
            };
            let before = first(&mut lines[..number - 1].iter().rev());
            let after = first(&mut lines[number..].iter());
            (number, snippet(lines[number - 1]), before, after)
        })
        .collect();
    let distinct = |pick: fn(&(usize, String, String, String)) -> &String| {
        found
            .iter()
            .map(pick)
            .collect::<std::collections::HashSet<_>>()
            .len()
    };
    // Prefer the neighbour that differs between matches.
    let use_after = distinct(|m| &m.2) < 2 && distinct(|m| &m.3) > 1;
    let mut message = format!(
        "edits[{index}].{field} matched {} times. Add context that tells them apart:",
        matches.len()
    );
    for (position, (number, line, before, after)) in found.iter().take(MAX_LISTED).enumerate() {
        let after_hint = (!before.is_empty()).then(|| format!("(after: {before})"));
        let before_hint = (!after.is_empty()).then(|| format!("(before: {after})"));
        let hint = if use_after {
            before_hint.or(after_hint)
        } else {
            after_hint.or(before_hint)
        };
        message.push_str(&format!(
            "\n  match {}, line {number}: {line}",
            position + 1
        ));
        if let Some(hint) = hint {
            message.push_str(&format!("  {hint}"));
        }
    }
    if let Some(rest) = found.len().checked_sub(MAX_LISTED).filter(|rest| *rest > 0) {
        message.push_str(&format!("\n  … and {rest} more"));
    }
    message
}

/// Whitespace runs as one space, trimmed, with the original offset of every byte.
fn collapse_whitespace(input: &str) -> (String, Vec<usize>) {
    let (mut collapsed, mut origins) = (String::new(), Vec::new());
    let mut pending = None;
    for (at, c) in input.char_indices() {
        if text::is_whitespace(c) {
            pending = pending.or(Some(at));
            continue;
        }
        if let Some(space) = pending.take()
            && !collapsed.is_empty()
        {
            collapsed.push(' ');
            origins.push(space);
        }
        collapsed.push(c);
        origins.extend(at..at + c.len_utf8());
    }
    (collapsed, origins)
}

fn not_found_message(content: &str, old: &str, index: usize, shown: &str, field: &str) -> String {
    let base = format!(
        "edits[{index}].{field} was not found in {shown}. Reread the file and use exact current text."
    );
    let (needle, _) = collapse_whitespace(old);
    if needle.is_empty() {
        return base;
    }
    let (haystack, origins) = collapse_whitespace(content);
    let Some(at) = haystack.find(&needle) else {
        return base;
    };
    let number = line_at(content, origins.get(at).copied().unwrap_or(0));
    let line = snippet(content.split('\n').nth(number - 1).unwrap_or_default());
    format!(
        "edits[{index}].{field} was not found in {shown}; only whitespace differs from line {number}: {line}"
    )
}

/// Applies one edit and returns the new text and the number of matches. `optional` (glob
/// edits) lets a file without a match pass unchanged; an ambiguous match still fails.
pub(super) fn apply_edit(
    content: &str,
    parsed: &ParsedEdit,
    shown: &str,
    optional: bool,
) -> Result<(String, u64), SdkError> {
    let ParsedEdit { index, edit, count } = parsed;
    let unchanged = || Ok((content.to_string(), 0));
    let unique = |needle: &str, field: &str| -> Result<Option<usize>, SdkError> {
        match match_offsets(content, needle)[..] {
            [] if optional => Ok(None),
            [] => Err(failed(not_found_message(
                content, needle, *index, shown, field,
            ))),
            [at] => Ok(Some(at)),
            ref offsets => Err(failed(format!(
                "{shown}: {}",
                ambiguous_message(content, offsets, *index, field)
            ))),
        }
    };
    let counted = |matches: u64, field: &str| -> Result<(), SdkError> {
        if optional && matches == 0 {
            return Ok(());
        }
        if let Some(count) = count.filter(|count| !optional && *count != matches) {
            return Err(failed(format!(
                "edits[{index}].{field} matched {matches} times in {shown}; count is {count}."
            )));
        }
        if matches == 0 {
            return Err(failed(format!(
                "edits[{index}].{field} matched nothing in {shown}."
            )));
        }
        Ok(())
    };
    let spliced = |start: usize, end: usize, new: &str| {
        let text = format!("{}{new}{}", &content[..start], &content[end..]);
        Ok((text, 1))
    };
    match edit {
        TextEdit::Exact {
            old,
            new,
            all: false,
        } => match unique(old, "oldText")? {
            Some(at) => spliced(at, at + old.len(), new),
            None => unchanged(),
        },
        TextEdit::Exact { old, new, .. } => {
            let matches = match_offsets(content, old).len() as u64;
            if matches == 0 && !optional {
                return Err(failed(not_found_message(
                    content, old, *index, shown, "oldText",
                )));
            }
            counted(matches, "oldText")?;
            Ok((content.replace(old, new), matches))
        }
        TextEdit::Regex {
            source,
            flags,
            replacement,
            all,
        } => {
            let replaced = nerve_sandbox::regex_replace(content, source, flags, replacement, *all)
                .map_err(failed)?;
            let matches = replaced.matches as u64;
            if !all {
                if matches == 0 && optional {
                    return unchanged();
                }
                if matches != 1 {
                    return Err(failed(format!(
                        "edits[{index}].pattern matched {matches} times in {shown}; without all: true or a g flag it must match exactly once."
                    )));
                }
            } else {
                counted(matches, "pattern")?;
            }
            Ok((replaced.text, matches))
        }
        TextEdit::Range {
            from,
            to,
            inclusive,
            new,
        } => {
            let Some(start) = unique(from, "from")? else {
                return unchanged();
            };
            let after = start + from.len();
            let Some(end) = content[after..].find(to.as_str()).map(|at| after + at) else {
                let field = if *inclusive { "through" } else { "upTo" };
                return Err(failed(format!(
                    "edits[{index}].{field} was not found after edits[{index}].from in {shown}."
                )));
            };
            spliced(start, if *inclusive { end + to.len() } else { end }, new)
        }
        TextEdit::Insert {
            anchor,
            before,
            text,
        } => {
            let field = if *before {
                "insertBefore"
            } else {
                "insertAfter"
            };
            let Some(at) = unique(anchor, field)? else {
                return unchanged();
            };
            let point = if *before { at } else { at + anchor.len() };
            spliced(point, point, text)
        }
        TextEdit::Whole { text } => Ok((text.clone(), 1)),
    }
}
