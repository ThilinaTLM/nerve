//! Chips, the header argument and the text formats of the card, ported from
//! `cards/card-presentation.ts`, `cards/lead-chip.ts` and
//! `tools/views/tool-presentation-helpers.ts`.

use crate::transcript::rows::PlannedOperation;

/// The colour family of a chip or glyph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Info,
    Success,
    Warning,
    Destructive,
}

/// One compact fact in the card's footer.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    /// Stable identity: chips keep their order of first appearance.
    pub key: String,
    pub text: String,
    pub tone: Tone,
    pub mono: bool,
    /// A file the chip opens.
    pub open_path: Option<String>,
}

impl Chip {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            key: String::new(),
            text,
            tone: Tone::Neutral,
            mono: false,
            open_path: None,
        }
    }

    pub fn keyed(key: &str, text: impl Into<String>) -> Self {
        Self {
            key: key.to_string(),
            ..Self::new(text)
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    pub fn open(mut self, path: impl Into<String>) -> Self {
        self.open_path = Some(path.into());
        self
    }

    /// The key a chip is deduplicated by: its own, else its text with numbers
    /// masked (`meta:` prefix as in `mergeMetaItems`).
    pub fn identity(&self, prefix: &str) -> String {
        if self.key.is_empty() {
            format!("{prefix}{}", mask_numbers(&self.text))
        } else {
            self.key.clone()
        }
    }
}

/// `3 files, 12 ms` → `# files, # ms`: a chip keeps its identity while its
/// counts change.
pub fn mask_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            if chars.peek() == Some(&'.') {
                let mut ahead = chars.clone();
                ahead.next();
                if ahead.peek().is_some_and(char::is_ascii_digit) {
                    chars.next();
                    while chars.peek().is_some_and(char::is_ascii_digit) {
                        chars.next();
                    }
                }
            }
            out.push('#');
        } else {
            out.push(c);
        }
    }
    out
}

/// The leading argument beside a card's name: a command, a path, a link.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrimaryArg {
    pub text: String,
    /// A file the argument opens.
    pub open_path: Option<String>,
    pub href: Option<String>,
}

impl PrimaryArg {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

/// "See Details" when more is hidden than the card shows.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailsAction {
    pub hidden: usize,
    pub label: &'static str,
}

pub const VIEW_TOOL_DETAILS_LABEL: &str = "See Details";

pub fn details_action_from_hidden(hidden: f64) -> Option<DetailsAction> {
    (hidden > 0.0).then_some(DetailsAction {
        hidden: hidden as usize,
        label: VIEW_TOOL_DETAILS_LABEL,
    })
}

/// More than `collapsed` lines or items in total.
pub fn details_action_for(total: usize, collapsed: usize) -> Option<DetailsAction> {
    details_action_from_hidden(total.saturating_sub(collapsed) as f64)
}

pub fn plural(count: usize, singular: &str, suffix: &str) -> String {
    format!("{count} {singular}{}", if count == 1 { "" } else { suffix })
}

pub fn plural_s(count: usize, singular: &str) -> String {
    plural(count, singular, "s")
}

/// `toFixed(1)`: ties round up, as in JavaScript.
fn fixed1(value: f64) -> String {
    format!("{:.1}", (value * 10.).round() / 10.)
}

pub fn format_byte_size(bytes: f64) -> String {
    if bytes < 1024. {
        return format!("{} B", bytes as u64);
    }
    let kb = bytes / 1024.;
    if kb < 1024. {
        return format!("{} KB", fixed1(kb));
    }
    format!("{} MB", fixed1(kb / 1024.))
}

/// `840ms`, `4.2s` (the result facts of python).
pub fn format_duration(ms: f64) -> String {
    if ms < 1000. {
        format!("{}ms", ms as u64)
    } else {
        format!("{}s", fixed1(ms / 1000.))
    }
}

/// Wall-clock elapsed time for work in flight: seconds while short, then
/// `m:ss`, then `h:mm:ss`.
pub fn format_elapsed(ms: f64) -> String {
    let total = (ms / 1000.).floor().max(0.) as u64;
    if total < 60 {
        return format!("{total}s");
    }
    let minutes = total / 60;
    let seconds = total % 60;
    if minutes < 60 {
        return format!("{minutes}:{seconds:02}");
    }
    format!("{}:{:02}:{seconds:02}", minutes / 60, minutes % 60)
}

/// Live stopwatch: `m:ss`, `h:mm:ss` past an hour.
pub fn format_clock(ms: f64) -> String {
    let total = (ms / 1000.).floor().max(0.) as u64;
    let seconds = total % 60;
    let minutes = (total / 60) % 60;
    let hours = total / 3600;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Final duration: `840ms`, `4.2s`, `1m 05s`.
pub fn format_final_duration(ms: f64) -> String {
    let value = ms.max(0.).round();
    if value < 1000. {
        return format!("{value}ms");
    }
    if value < 60_000. {
        return format!("{}s", fixed1(value / 1000.));
    }
    let total = (value / 1000.).floor() as u64;
    format!("{}m {:02}s", total / 60, total % 60)
}

/// `operation · target` lines for the operations a script contains: one per
/// target, the bare operation when its targets are unknown, `×n` for repeats.
pub fn operation_lines(operations: &[PlannedOperation]) -> Vec<String> {
    let mut out = Vec::new();
    for op in operations {
        let times = if op.count > 1 {
            format!(" ×{}", op.count)
        } else {
            String::new()
        };
        let mut lines: Vec<String> = op
            .targets
            .iter()
            .map(|t| format!("{} · {t}", op.operation))
            .collect();
        if lines.is_empty() {
            out.push(format!("{}{times}", op.operation));
            continue;
        }
        if !op.targets_known {
            lines.push(format!("{} · other targets", op.operation));
        }
        if op.count > 1 && lines.len() == 1 {
            out.push(format!("{}{times}", lines[0]));
        } else {
            out.extend(lines);
        }
    }
    out
}

#[cfg(test)]
#[path = "tests/chips.rs"]
mod tests;
