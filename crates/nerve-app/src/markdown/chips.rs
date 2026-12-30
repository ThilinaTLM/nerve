//! The labels of image chips. A shaped line has one font size, so a chip's
//! smaller label is painted by itself ([`super::frames`]) over no-break spaces
//! that keep its room in the line, as in the composer (`nerve_ui`'s
//! `text_area::chips`).

use std::borrow::Cow;

use gpui::{App, SharedString, font, px};
use nerve_ui::TextRole;
use nerve_ui::style::FONT_SANS;

use super::render::PAD;

/// The label's size in prose, as a part of the size of the text around it: the
/// size of the composer's chips. A table's text has that size already.
const PROSE_EM: f32 = TextRole::Ui.size().0 / TextRole::Body.size().0;
/// Space in a chip, in ems of the text around it: before the icon, the icon,
/// between the icon and the label, after the label.
pub const LEFT_EM: f32 = 0.35;
pub const ICON_EM: f32 = 0.78;
pub const GAP_EM: f32 = 0.27;
pub const RIGHT_EM: f32 = 0.4;
/// The widest label, in ems of the text around it. A chip does not wrap, and
/// in a table it is the least width of its column.
const MAX_EM: f32 = 18.;
const MAX_CELL_EM: f32 = 11.;
/// The size glyphs are measured at.
const MEASURE: f32 = 100.;

/// What a chip shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: SharedString,
    /// The whole alt text.
    pub alt: SharedString,
    /// The alt text is too long to show whole.
    pub cut: bool,
    /// Its size, in ems of the text around it.
    pub em: f32,
    /// The no-break spaces that keep room for the chip.
    pub spaces: usize,
}

/// The label of an image with the text `alt`, in prose or a table's `cell`.
pub fn label(alt: &str, cell: bool, cx: &App) -> Label {
    let advance = advances(cx);
    let (max, em) = if cell {
        (MAX_CELL_EM, 1.)
    } else {
        (MAX_EM, PROSE_EM)
    };
    // A line break would end the shaped line.
    let alt = alt.replace(char::is_whitespace, " ");
    let (text, width) = shorten(&alt, max / em, &advance);
    let around = LEFT_EM + ICON_EM + GAP_EM + RIGHT_EM;
    let spaces = (around + width * em) / advance(PAD).max(0.05);
    Label {
        cut: text != alt,
        em,
        text: text.into(),
        alt: alt.into(),
        spaces: spaces.ceil() as usize,
    }
}

/// `alt` in at most `max` ems of the label, and its width.
pub fn shorten_to(alt: &str, max: f32, cx: &App) -> (String, f32) {
    shorten(alt, max, advances(cx))
}

/// The width of a character in the label's font, in ems.
fn advances(cx: &App) -> impl Fn(char) -> f32 {
    let system = cx.text_system().clone();
    let sans = system.resolve_font(&font(FONT_SANS));
    move |ch| {
        system
            .advance(sans, px(MEASURE), ch)
            .map_or(0.5, |a| a.width.as_f32() / MEASURE)
    }
}

/// Openings that say what the chip's icon already does.
const OPENINGS: [&str; 4] = ["screenshot", "image", "picture", "photo"];
/// A clause is a title of its own if it fills this part of the room.
const MIN_CLAUSE: f32 = 0.4;
/// The part of the room for the last words, when the middle is left out.
const TAIL: f32 = 0.5;

/// `text` in at most `max`, and its width. Of a text that is too long, the
/// first of these that fits:
/// 1. without "A screenshot of";
/// 2. its opening clause: "The review dialog…" of "The review dialog, after…";
/// 3. its first and last whole words, which name the subject and tell similar
///    texts apart: "The review dialog … declining another";
/// 4. the start and end of a single long word, such as a file name.
fn shorten(text: &str, max: f32, advance: impl Fn(char) -> f32) -> (String, f32) {
    let width = |s: &str| s.chars().map(&advance).sum::<f32>();
    let whole = width(text);
    if whole <= max {
        return (text.to_string(), whole);
    }
    let text = &*without_opening(text);
    let whole = width(text);
    if whole <= max {
        return (text.to_string(), whole);
    }
    if let Some(clause) = clause(text, max * MIN_CLAUSE, max - advance('…'), width) {
        let short = format!("{clause}…");
        let width = width(&short);
        return (short, width);
    }

    let words: Vec<&str> = text.split_whitespace().collect();
    let gap = " … ";
    let room = max - width(gap);
    let space = advance(' ');
    // How many of `words` fit in `room`, and their width.
    let fitting = |words: &mut dyn Iterator<Item = &&str>, room: f32| {
        let (mut count, mut used) = (0, 0.);
        for word in words {
            let next = used + width(word) + if count > 0 { space } else { 0. };
            if next > room {
                break;
            }
            (count, used) = (count + 1, next);
        }
        (count, used)
    };
    let (last, used) = fitting(&mut words.iter().rev(), room * TAIL);
    let (first, _) = fitting(&mut words.iter(), room - used);
    let short = if first > 0 && last > 0 {
        let head = words[..first].join(" ");
        let head = head.trim_end_matches(|c: char| c.is_ascii_punctuation() && c != ')');
        format!("{head}{gap}{}", words[words.len() - last..].join(" "))
    } else {
        middle(text, max, &advance)
    };
    let width = width(&short);
    (short, width)
}

/// `text` without an opening such as "A screenshot of".
fn without_opening(text: &str) -> Cow<'_, str> {
    let strip = |text: &'_ str, word: &str| {
        let head = text.get(..word.len())?;
        let rest = head
            .eq_ignore_ascii_case(word)
            .then(|| &text[word.len()..])?;
        Some(rest.strip_prefix(' ')?.len())
    };
    let after = |text: &'_ str, words: &[&str]| {
        words
            .iter()
            .find_map(|word| strip(text, word))
            .map(|left| text.len() - left)
    };
    let mut at = after(text, &["a", "an", "the"]).unwrap_or(0);
    let Some(noun) = after(&text[at..], &OPENINGS) else {
        return Cow::Borrowed(text);
    };
    at += noun;
    let Some(link) = after(&text[at..], &["of", "showing", "that shows"]) else {
        return Cow::Borrowed(text);
    };
    let mut rest = text[at + link..].chars();
    match rest.next() {
        Some(first) => Cow::Owned(first.to_uppercase().chain(rest).collect()),
        None => Cow::Borrowed(text),
    }
}

/// The longest start of `text` that ends with a clause and is from `min` to
/// `max` wide.
fn clause(text: &str, min: f32, max: f32, width: impl Fn(&str) -> f32) -> Option<&str> {
    const ENDS: [&str; 8] = [": ", "; ", ", ", ". ", " (", " – ", " — ", " - "];
    let mut ends: Vec<usize> = ENDS
        .iter()
        .flat_map(|end| text.match_indices(end))
        .map(|(at, _)| at)
        .collect();
    ends.sort_unstable();
    ends.into_iter()
        .map(|at| &text[..at])
        .take_while(|start| width(start) <= max)
        .filter(|start| width(start) >= min)
        .last()
}

/// The start and end of `text`, cut anywhere.
fn middle(text: &str, max: f32, advance: impl Fn(char) -> f32) -> String {
    let half = (max - advance('…')) / 2.;
    let fitting = |chars: &mut dyn Iterator<Item = char>| {
        let mut used = 0.;
        chars
            .take_while(|ch| {
                used += advance(*ch);
                used <= half
            })
            .collect::<Vec<char>>()
    };
    let mut short: String = fitting(&mut text.chars()).into_iter().collect();
    short.push('…');
    short.extend(fitting(&mut text.chars().rev()).into_iter().rev());
    short
}

#[cfg(test)]
#[path = "tests/chips.rs"]
mod tests;
