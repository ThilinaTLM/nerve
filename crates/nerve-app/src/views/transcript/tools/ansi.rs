//! ANSI escape handling for terminal output, ported from
//! `ui-kit/src/lib/terminal/ansi.ts`: SGR styles and colours become styled
//! spans over the visible text; other CSI and OSC sequences are dropped.
//! The basic sixteen colours (and 256-colour indices 0–15) are palette slots
//! the theme resolves; higher 256-colour indices and truecolor stay literal.
//! `find_urls` ports the web's HTTP(S) URL detection for log output.

use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;
use url::Url;

/// A colour named by the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnsiColor {
    /// One of the sixteen palette slots: 0–7 normal, 8–15 bright.
    Palette(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnsiStyle {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
    pub hidden: bool,
    pub strike: bool,
    pub fg: Option<AnsiColor>,
    pub bg: Option<AnsiColor>,
}

impl AnsiStyle {
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// Text with the escapes removed, and the styled byte ranges of it
/// (ascending, non-overlapping; plain text has no span).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnsiText {
    pub text: String,
    pub spans: Vec<(Range<usize>, AnsiStyle)>,
}

/// Parses `input`. Cheap for text without escapes: no spans, one copy.
pub fn parse(input: &str) -> AnsiText {
    let mut out = AnsiText::default();
    if !input.contains('\x1b') {
        out.text = input.to_string();
        return out;
    }
    let bytes = input.as_bytes();
    let mut style = AnsiStyle::default();
    let mut plain_start = 0;
    let mut i = 0;
    let push = |out: &mut AnsiText, text: &str, style: AnsiStyle| {
        if text.is_empty() {
            return;
        }
        let start = out.text.len();
        out.text.push_str(text);
        if !style.is_plain() {
            out.spans.push((start..out.text.len(), style));
        }
    };
    while i < bytes.len() {
        if bytes[i] != 0x1b {
            i += 1;
            continue;
        }
        push(&mut out, &input[plain_start..i], style);
        match bytes.get(i + 1) {
            Some(b'[') => {
                let Some(end) = (i + 2..bytes.len()).find(|&j| (0x40..=0x7e).contains(&bytes[j]))
                else {
                    plain_start = bytes.len();
                    break;
                };
                if bytes[end] == b'm' {
                    style = apply_sgr(style, &input[i + 2..end]);
                }
                i = end + 1;
            }
            Some(b']') => {
                let Some(end) = osc_end(bytes, i + 2) else {
                    plain_start = bytes.len();
                    break;
                };
                i = end + 1;
            }
            // Any other escape drops itself and the next character.
            Some(_) => {
                i += 1;
                i += input[i..].chars().next().map_or(0, char::len_utf8);
            }
            None => i = bytes.len(),
        }
        plain_start = i;
    }
    if plain_start < bytes.len() {
        push(&mut out, &input[plain_start..], style);
    }
    out
}

/// The index of the last byte of an OSC terminator (BEL or ESC `\`).
fn osc_end(bytes: &[u8], from: usize) -> Option<usize> {
    let bel = (from..bytes.len()).find(|&j| bytes[j] == 0x07);
    let st = (from..bytes.len().saturating_sub(1))
        .find(|&j| bytes[j] == 0x1b && bytes[j + 1] == b'\\')
        .map(|j| j + 1);
    match (bel, st) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

fn params(body: &str) -> Vec<Option<i64>> {
    if body.trim().is_empty() {
        return vec![Some(0)];
    }
    body.split([';', ':'])
        .map(|part| {
            if part.is_empty() {
                Some(0)
            } else {
                part.parse().ok()
            }
        })
        .collect()
}

fn clamp_byte(value: i64) -> u8 {
    value.clamp(0, 255) as u8
}

/// The xterm-256 colour of an index of 16 or more.
fn xterm256(index: u8) -> AnsiColor {
    if index >= 232 {
        let gray = 8 + (index - 232) * 10;
        return AnsiColor::Rgb(gray, gray, gray);
    }
    let offset = index - 16;
    let component = |i: u8| if i == 0 { 0 } else { 55 + i * 40 };
    AnsiColor::Rgb(
        component(offset / 36),
        component((offset % 36) / 6),
        component(offset % 6),
    )
}

fn apply_sgr(mut style: AnsiStyle, body: &str) -> AnsiStyle {
    let params = params(body);
    let mut i = 0;
    while i < params.len() {
        let Some(code) = params[i] else {
            i += 1;
            continue;
        };
        match code {
            0 => style = AnsiStyle::default(),
            1 => {
                style.bold = true;
                style.dim = false;
            }
            2 => {
                style.dim = true;
                style.bold = false;
            }
            3 => style.italic = true,
            4 => style.underline = true,
            7 => style.inverse = true,
            8 => style.hidden = true,
            9 => style.strike = true,
            21 | 22 => {
                style.bold = false;
                style.dim = false;
            }
            23 => style.italic = false,
            24 => style.underline = false,
            27 => style.inverse = false,
            28 => style.hidden = false,
            29 => style.strike = false,
            39 => style.fg = None,
            49 => style.bg = None,
            30..=37 => style.fg = Some(AnsiColor::Palette((code - 30) as u8)),
            90..=97 => style.fg = Some(AnsiColor::Palette((code - 90 + 8) as u8)),
            40..=47 => style.bg = Some(AnsiColor::Palette((code - 40) as u8)),
            100..=107 => style.bg = Some(AnsiColor::Palette((code - 100 + 8) as u8)),
            38 | 48 => {
                let (color, used) = extended_color(&params[i + 1..]);
                if let Some(color) = color {
                    if code == 38 {
                        style.fg = Some(color);
                    } else {
                        style.bg = Some(color);
                    }
                }
                i += used;
            }
            _ => {}
        }
        i += 1;
    }
    style
}

/// A `5;n` or `2;r;g;b` colour, and how many parameters it used (the mode
/// is always used, as on the web).
fn extended_color(rest: &[Option<i64>]) -> (Option<AnsiColor>, usize) {
    match rest.first().copied().flatten() {
        Some(5) => match rest.get(1).copied().flatten() {
            Some(n) => {
                let index = clamp_byte(n);
                let color = if index < 16 {
                    AnsiColor::Palette(index)
                } else {
                    xterm256(index)
                };
                (Some(color), 2)
            }
            None => (None, 1),
        },
        Some(2) => match (
            rest.get(1).copied().flatten(),
            rest.get(2).copied().flatten(),
            rest.get(3).copied().flatten(),
        ) {
            (Some(r), Some(g), Some(b)) => (
                Some(AnsiColor::Rgb(clamp_byte(r), clamp_byte(g), clamp_byte(b))),
                4,
            ),
            _ => (None, 1),
        },
        _ => (None, 1),
    }
}

/// The visible text after ANSI escapes are removed.
pub fn visible_text(input: &str) -> String {
    parse(input).text
}

/// An HTTP(S) link in the visible text of a terminal line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlLink {
    /// Byte range in the visible text (ANSI escapes removed).
    pub range: Range<usize>,
    pub url: String,
}

/// Finds HTTP(S) links in visible terminal text, as the web's
/// `ansiToHtml(..., { linkifyUrls: true })`: trailing sentence punctuation
/// and unbalanced closing brackets stay outside the link, and only URLs that
/// parse as `http` or `https` are kept.
pub fn find_urls(text: &str) -> Vec<UrlLink> {
    static URL_PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = URL_PATTERN
        .get_or_init(|| Regex::new(r#"(?i)https?://[^\s<>"']+"#).expect("valid URL pattern"));
    pattern
        .find_iter(text)
        .filter_map(|found| {
            let raw = found.as_str();
            let url = trim_url_punctuation(raw);
            if url.is_empty() || !is_safe_web_url(url) {
                return None;
            }
            let start = found.start();
            Some(UrlLink {
                range: start..start + url.len(),
                url: url.to_string(),
            })
        })
        .collect()
}

fn trim_url_punctuation(value: &str) -> &str {
    let mut end = value.len();
    while end > 0 {
        let last = value[..end].chars().next_back().expect("nonempty prefix");
        if matches!(last, '.' | ',' | ';' | ':' | '!' | '?') {
            end -= last.len_utf8();
            continue;
        }
        let opening = match last {
            ')' => Some('('),
            ']' => Some('['),
            '}' => Some('{'),
            _ => None,
        };
        if let Some(opening) = opening {
            let candidate = &value[..end];
            if candidate.matches(last).count() > candidate.matches(opening).count() {
                end -= last.len_utf8();
                continue;
            }
        }
        break;
    }
    &value[..end]
}

/// Whether a URL that came from a model, a tool, a repository or an extension
/// may be handed to the system (or the browser) to open: web pages only, never
/// a file, a program's own scheme or a script.
pub(crate) fn is_safe_web_url(value: &str) -> bool {
    Url::parse(value)
        .ok()
        .is_some_and(|url| matches!(url.scheme(), "http" | "https"))
}

#[cfg(test)]
#[path = "tests/ansi.rs"]
mod tests;
