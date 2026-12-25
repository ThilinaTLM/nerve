//! What a tool call's page shows, as one flat list of rows, so the list draws
//! only the visible ones however long an output is. Pure: the view styles the
//! rows.

use std::ops::Range;

use serde_json::{Map, Value};

use crate::views::transcript::tools::ansi::{self, AnsiStyle};

/// Spaces a tab is shown as.
const TAB: &str = "    ";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionId {
    Input,
    Output,
    Raw,
}

/// How a section's text is coloured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Format {
    /// Process output with its colour codes.
    Terminal,
    /// A `markdown::highlight` language, or plain text.
    Code(Option<String>),
    Diff,
}

/// The text of a section, split into lines once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lines {
    pub format: Format,
    pub text: String,
    pub ranges: Vec<Range<usize>>,
    /// The number shown beside each line.
    pub numbers: Vec<Option<usize>>,
    /// The colours of process output, over the whole text.
    pub styles: Vec<(Range<usize>, AnsiStyle)>,
}

impl Lines {
    pub fn new(text: &str, format: Format) -> Self {
        let (text, styles) = clean(text, format == Format::Terminal);
        let mut ranges = Vec::new();
        let mut at = 0;
        for line in text.trim_end_matches('\n').split('\n') {
            ranges.push(at..at + line.len());
            at += line.len() + 1;
        }
        let numbers = if format == Format::Diff {
            diff_numbers(&text, &ranges)
        } else {
            vec![None; ranges.len()]
        };
        Self {
            format,
            text,
            ranges,
            numbers,
            styles,
        }
    }

    pub fn numbered_from(mut self, first: usize) -> Self {
        self.numbers = (0..self.ranges.len()).map(|ix| Some(first + ix)).collect();
        self
    }

    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn line(&self, ix: usize) -> &str {
        &self.text[self.ranges[ix].clone()]
    }
}

/// Removes characters no font has, and reads the colours of process output.
/// Shaping looks for such characters in every installed font, which blocks the
/// window for seconds on a long output.
fn clean(text: &str, terminal: bool) -> (String, Vec<(Range<usize>, AnsiStyle)>) {
    let mut out = String::with_capacity(text.len());
    for c in text.replace("\r\n", "\n").chars() {
        match c {
            '\n' => out.push('\n'),
            '\t' => out.push_str(TAB),
            // A progress line that draws over itself stays one line.
            '\r' => out.push(' '),
            // A bell can end an escape sequence.
            '\u{1b}' | '\u{7}' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    let parsed = ansi::parse(&out);
    // As long as the bell, so the ranges stay right.
    let text = parsed.text.replace('\u{7}', " ");
    (text, if terminal { parsed.spans } else { Vec::new() })
}

/// The part of `spans` on the line at `line`, counted from its start.
pub fn spans_on<T: Clone>(
    spans: &[(Range<usize>, T)],
    line: &Range<usize>,
) -> Vec<(Range<usize>, T)> {
    let first = spans.partition_point(|(range, _)| range.end <= line.start);
    spans[first..]
        .iter()
        .take_while(|(range, _)| range.start < line.end)
        .map(|(range, value)| {
            let start = range.start.max(line.start) - line.start;
            (start..range.end.min(line.end) - line.start, value.clone())
        })
        .collect()
}

/// New-file line numbers of a unified diff (old ones for removed lines).
fn diff_numbers(text: &str, ranges: &[Range<usize>]) -> Vec<Option<usize>> {
    let mut at: Option<(usize, usize)> = None;
    ranges
        .iter()
        .map(|range| {
            let line = &text[range.clone()];
            if let Some(start) = hunk_start(line) {
                at = Some(start);
                return None;
            }
            let (old, new) = at.as_mut()?;
            let shown = match line.as_bytes().first() {
                Some(b'-') => {
                    *old += 1;
                    *old
                }
                Some(b'+') => {
                    *new += 1;
                    *new
                }
                Some(b'\\') => return None,
                _ => {
                    *old += 1;
                    *new += 1;
                    *new
                }
            };
            Some(shown - 1)
        })
        .collect()
}

/// `(old, new)` first lines of `@@ -12,11 +12,11 @@`.
fn hunk_start(line: &str) -> Option<(usize, usize)> {
    let mut parts = line.strip_prefix("@@ -")?.split(' ');
    let first = |part: &str| part.split(',').next()?.parse().ok();
    Some((
        first(parts.next()?)?,
        first(parts.next()?.strip_prefix('+')?)?,
    ))
}

/// The part of an output the agent did not get, from the notice that ends its
/// copy (`packages/tools` `headTailText`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    /// Lines of the whole output shown before and after the cut.
    pub head: usize,
    pub tail_start: usize,
    pub total: usize,
    /// `71.2 KB`.
    pub omitted: String,
    /// The file with the whole output, when there is one.
    pub path: Option<String>,
}

impl Cut {
    fn parse(notice: &str) -> Option<Self> {
        let body = notice.strip_prefix("[Showing lines ")?.strip_suffix(']')?;
        let (ranges, rest) = body.split_once(" of ")?;
        let (total, rest) = rest.split_once("; ")?;
        let (omitted, rest) = rest.split_once(" omitted.")?;
        let total: usize = total.parse().ok()?;
        let range = |text: &str| -> Option<(usize, usize)> {
            let (from, to) = text.split_once('-')?;
            Some((from.parse().ok()?, to.parse().ok()?))
        };
        let (head, tail_start) = match ranges.split_once(" and ") {
            Some((head, tail)) => (range(head)?.1, range(tail)?.0),
            None => match range(ranges)? {
                (1, to) => (to, total + 1),
                (from, _) => (0, from),
            },
        };
        if tail_start <= head + 1 || tail_start > total + 1 {
            return None;
        }
        let path = rest
            .trim()
            .strip_prefix("Full output: ")
            // Separate files per stream have no common line numbers.
            .filter(|p| !p.starts_with("stdout: ") && !p.starts_with("stderr: "))
            .map(str::to_string);
        Some(Self {
            head,
            tail_start,
            total,
            omitted: omitted.to_string(),
            path,
        })
    }

    pub fn hidden(&self) -> usize {
        self.tail_start - self.head - 1
    }

    pub fn seen(&self) -> usize {
        self.total - self.hidden()
    }
}

/// Which lines of an output have numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Numbers {
    Off,
    /// Process output without its status line (`exit 0`), which ends the
    /// output, or starts it when lines were cut.
    Process,
    /// The lines of a file from `first`; the reply can go on after them.
    File {
        first: usize,
        count: usize,
    },
}

/// `quick_script` prints values as compact JSON for the agent; this indents
/// the lines that are one whole object or array, for the reader. The text of
/// every value stays as printed. `None` when no line is one.
pub fn indent_json_lines(text: &str) -> Option<String> {
    let mut changed = false;
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| match indent_compact(line.trim()) {
            Some(indented) => {
                changed = true;
                indented
            }
            None => line.to_string(),
        })
        .collect();
    changed.then(|| lines.join("\n"))
}

/// `value` over several lines, if it is an object or array written without
/// spaces between its parts.
fn indent_compact(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    if value.len() < 3
        || !matches!(
            (bytes[0], bytes[bytes.len() - 1]),
            (b'{', b'}') | (b'[', b']')
        )
    {
        return None;
    }
    serde_json::from_str::<serde::de::IgnoredAny>(value).ok()?;
    let mut out = String::with_capacity(value.len() * 2);
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", depth));
    };
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => quoted = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                out.push(c);
            }
            '{' | '[' => {
                out.push(c);
                let close = if c == '{' { '}' } else { ']' };
                if chars.peek() == Some(&close) {
                    out.extend(chars.next());
                } else {
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            // Spaced JSON is left as printed.
            c if c.is_ascii_whitespace() => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

/// The agent's copy of an output around its cut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// Before the cut, or everything.
    pub before: Lines,
    pub cut: Option<Cut>,
    pub after: Option<Lines>,
}

impl Output {
    /// `is_file` tells the files of this call: a command can print the notice
    /// of another call.
    pub fn new(
        text: &str,
        format: Format,
        numbers: Numbers,
        is_file: impl Fn(&str) -> bool,
    ) -> Self {
        let trimmed = text.trim_end_matches('\n');
        let (body, notice) = trimmed.rsplit_once('\n').unwrap_or(("", trimmed));
        let cut = Cut::parse(notice).filter(|cut| cut.path.as_deref().is_none_or(is_file));
        let Some(cut) = cut else {
            let mut lines = Lines::new(text, format);
            let last = lines.len() - 1;
            let (first, count) = match numbers {
                Numbers::Off => (0, 0),
                Numbers::Process if is_status(lines.line(last)) => {
                    // An empty line can keep the status apart.
                    let apart = last > 0 && lines.line(last - 1).is_empty();
                    (1, last - usize::from(apart))
                }
                Numbers::Process => (1, lines.len()),
                Numbers::File { first, count } => (first, count),
            };
            for (ix, number) in lines.numbers.iter_mut().take(count).enumerate() {
                *number = Some(first + ix);
            }
            return Self {
                before: lines,
                cut: None,
                after: None,
            };
        };
        let lines: Vec<&str> = body.split('\n').collect();
        let tail = cut.total + 1 - cut.tail_start;
        let after_at = lines.len().saturating_sub(tail);
        // A mark stands between two shown parts only.
        let mark = usize::from(cut.head > 0 && tail > 0);
        let before_end = after_at.saturating_sub(mark);
        let mut before = Lines::new(&lines[..before_end].join("\n"), format.clone());
        // Status lines (`exit 0`) come before the output and are not part of it.
        let status = before_end.saturating_sub(cut.head);
        for (ix, number) in before.numbers.iter_mut().enumerate() {
            *number = (ix >= status && before_end > 0).then(|| ix + 1 - status);
        }
        let after = (tail > 0).then(|| {
            Lines::new(&lines[after_at..].join("\n"), format).numbered_from(cut.tail_start)
        });
        Self {
            before,
            cut: Some(cut),
            after,
        }
    }

    /// `301 lines · the agent saw 30`.
    pub fn summary(&self) -> String {
        let lines = |n: usize| format!("{n} {}", if n == 1 { "line" } else { "lines" });
        match &self.cut {
            Some(cut) => format!("{} · the agent saw {}", lines(cut.total), cut.seen()),
            None => match self.before.numbers.iter().flatten().count() {
                0 if self.before.len() == 1 => String::new(),
                0 => lines(self.before.len()),
                numbered => lines(numbered),
            },
        }
    }
}

fn is_status(line: &str) -> bool {
    line.strip_prefix("exit ")
        .is_some_and(|code| code.parse::<i64>().is_ok())
}

/// The lines the agent did not get, from the file with the whole output.
pub fn hidden_lines(file: &str, cut: &Cut, format: Format) -> Lines {
    let lines: Vec<&str> = file.trim_end_matches('\n').split('\n').collect();
    let end = (cut.tail_start - 1).min(lines.len());
    let start = cut.head.min(end);
    Lines::new(&lines[start..end].join("\n"), format).numbered_from(start + 1)
}

/// An argument, or a part of a nested one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// How deep it is nested.
    pub depth: usize,
    pub name: String,
    /// Empty for a name with parts below it.
    pub value: String,
}

/// The arguments beside the main text, by name, in the order they were given.
pub fn fields(arguments: &Map<String, Value>, except: &[&str]) -> Vec<Field> {
    let mut out = Vec::new();
    for (name, value) in arguments {
        if !except.contains(&name.as_str()) {
            add_field(&mut out, 0, name.clone(), value);
        }
    }
    out
}

fn add_field(out: &mut Vec<Field>, depth: usize, name: String, value: &Value) {
    let parts: Vec<(String, &Value)> = match value {
        Value::Object(fields) => fields.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(items) if items.iter().any(|i| i.is_object() || i.is_array()) => {
            let numbered = items.iter().enumerate();
            numbered.map(|(ix, v)| ((ix + 1).to_string(), v)).collect()
        }
        _ => Vec::new(),
    };
    let text = if parts.is_empty() {
        clean(&field_text(value), false).0
    } else {
        String::new()
    };
    out.push(Field {
        depth,
        name,
        value: text,
    });
    for (name, value) in parts {
        add_field(out, depth + 1, name, value);
    }
}

fn field_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) if !items.is_empty() => {
            items.iter().map(field_text).collect::<Vec<_>>().join(", ")
        }
        other => other.to_string(),
    }
}

/// The edits as removed and added lines, until the result brings its diff.
pub fn edits_as_diff(arguments: &Map<String, Value>) -> String {
    let mut out = Vec::new();
    for edit in arguments
        .get("edits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for (name, mark) in [("oldText", '-'), ("newText", '+')] {
            if let Some(text) = edit.get(name).and_then(Value::as_str) {
                out.extend(text.lines().map(|line| format!("{mark}{line}")));
            }
        }
    }
    out.join("\n")
}

/// Which lines a row's text is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Input,
    Before,
    Hidden,
    After,
    Raw,
}

/// One row of the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Heading,
    Section(SectionId),
    Line(Part, usize),
    /// An argument of the input.
    Field(usize),
    /// Where the agent's copy was cut.
    Cut,
    Image(String),
    /// A muted sentence in place of content.
    Note(&'static str),
    Loading,
    Failed,
}

impl Row {
    /// Whether the row is in a section's box, so neighbours form one surface.
    pub fn boxed(&self) -> bool {
        !matches!(self, Row::Heading | Row::Section(_) | Row::Image(_))
    }
}

/// The range of `old` that differs from `new`, and how many rows replace it.
pub fn changed(old: &[Row], new: &[Row]) -> Option<(Range<usize>, usize)> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    if start == old.len() && start == new.len() {
        return None;
    }
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    Some((start..old.len() - end, new.len() - end - start))
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
