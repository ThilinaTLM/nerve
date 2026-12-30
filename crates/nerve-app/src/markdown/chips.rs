//! The labels of image chips. A shaped line has one font size, so a chip's
//! smaller label is painted by itself ([`super::frames`]) over no-break spaces
//! that keep its room in the line, as in the composer (`nerve_ui`'s
//! `text_area::chips`).

use gpui::{App, FontId, SharedString, font, px};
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
    /// The alt text was too long to show whole.
    pub cut: bool,
    /// Its size, in ems of the text around it.
    pub em: f32,
    /// The no-break spaces that keep room for the chip.
    pub spaces: usize,
}

/// The label of an image with the text `alt`, in prose or a table's `cell`.
pub fn label(alt: &str, cell: bool, cx: &App) -> Label {
    let system = cx.text_system();
    let sans: FontId = system.resolve_font(&font(FONT_SANS));
    let advance = |ch: char| {
        system
            .advance(sans, px(MEASURE), ch)
            .map_or(0.5, |a| a.width.as_f32() / MEASURE)
    };
    let (max, em) = if cell {
        (MAX_CELL_EM, 1.)
    } else {
        (MAX_EM, PROSE_EM)
    };
    // A line break would end the shaped line.
    let alt = alt.replace(char::is_whitespace, " ");
    let (text, width) = fit(&alt, max / em, advance);
    let around = LEFT_EM + ICON_EM + GAP_EM + RIGHT_EM;
    let spaces = (around + width * em) / advance(PAD).max(0.05);
    Label {
        cut: text != alt,
        em,
        text: text.into(),
        spaces: spaces.ceil() as usize,
    }
}

/// `text`, or its start and an ellipsis, in at most `max`; and its width.
fn fit(text: &str, max: f32, advance: impl Fn(char) -> f32) -> (String, f32) {
    let ellipsis = advance('…');
    let mut width = 0.;
    // Where the text ends if it has to be cut.
    let mut cut = (0, 0.);
    for (at, ch) in text.char_indices() {
        if width + ellipsis <= max {
            cut = (at, width);
        }
        width += advance(ch);
        if width > max {
            let (at, width) = cut;
            return (format!("{}…", text[..at].trim_end()), width + ellipsis);
        }
    }
    (text.to_string(), width)
}

#[cfg(test)]
#[path = "tests/chips.rs"]
mod tests;
