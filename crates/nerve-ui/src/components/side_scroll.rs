//! `SideScroll`: one sideways offset shared by the rows of a list, for code
//! whose long lines do not wrap. Each row puts its text in [`SideScroll::clip`],
//! so line numbers beside it stay in place and all rows move together. The
//! view reports the width of the widest line ([`code_width`]) and wheel events,
//! and shows a `horizontal_scrollbar` for the handle.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, Div, Hsla, IntoElement, ParentElement, Pixels, Point, ScrollEvent, Styled, TextRun,
    Window, canvas, div, point, px, size,
};

use super::ScrollableHandle;
use crate::style::{FONT_MONO, TextRole};

#[derive(Default)]
struct Inner {
    /// How far the text is moved to the left, from 0.
    scrolled: Cell<Pixels>,
    content: Cell<Pixels>,
    /// The width of the rows' text column at the last layout.
    viewport: Cell<Pixels>,
}

#[derive(Clone, Default)]
pub struct SideScroll(Rc<Inner>);

impl SideScroll {
    /// The width of the widest row's text.
    pub fn set_content_width(&self, width: Pixels) {
        self.0.content.set(width);
    }

    /// Back to the start of the lines.
    pub fn reset(&self) {
        self.0.scrolled.set(px(0.));
    }

    /// Scrolls by a mostly sideways wheel event; whether the offset changed.
    pub fn wheel(&self, event: &ScrollEvent, window: &Window) -> bool {
        let delta = event.delta.pixel_delta(window.line_height());
        if delta.x.abs() <= delta.y.abs() {
            return false;
        }
        let before = self.offset();
        self.set_offset(point(before.x + delta.x, px(0.)));
        self.offset() != before
    }

    /// The text column of one row, showing `text` at the shared offset.
    pub fn clip(&self, text: impl IntoElement) -> Div {
        let inner = self.0.clone();
        div()
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(
                canvas(
                    move |bounds, _, _| inner.viewport.set(bounds.size.width),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(div().flex_none().ml(self.offset().x).child(text))
    }
}

impl ScrollableHandle for SideScroll {
    fn offset(&self) -> Point<Pixels> {
        point(-self.0.scrolled.get().min(self.max_offset().x), px(0.))
    }
    fn max_offset(&self) -> Point<Pixels> {
        let max = self.0.content.get() - self.0.viewport.get();
        point(max.max(px(0.)), px(0.))
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        let scrolled = (-offset.x).max(px(0.)).min(self.max_offset().x);
        self.0.scrolled.set(scrolled);
    }
    fn viewport(&self) -> Bounds<Pixels> {
        Bounds::new(Point::default(), size(self.0.viewport.get(), px(0.)))
    }
}

/// The width of the widest of `lines` in `TextRole::Code`. Only the line with
/// the most columns is measured.
pub fn code_width<T: AsRef<str>>(lines: impl Iterator<Item = T>, window: &Window) -> Pixels {
    let Some(widest) = lines.max_by_key(|line| columns(line.as_ref())) else {
        return px(0.);
    };
    let widest = widest.as_ref().to_string();
    let run = TextRun {
        len: widest.len(),
        font: gpui::font(FONT_MONO),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = TextRole::Code.size().to_pixels(window.rem_size());
    let line = (window.text_system()).shape_line(widest.into(), size, &[run], None);
    line.width.ceil()
}

/// Roughly how many columns `text` takes, to find the widest line: East Asian
/// characters and emoji take two.
fn columns(text: &str) -> usize {
    text.chars()
        .map(|c| {
            if c >= '\u{1100}' && !('\u{2000}'..'\u{2e80}').contains(&c) {
                2
            } else {
                1
            }
        })
        .sum()
}

#[cfg(test)]
#[path = "tests/side_scroll.rs"]
mod tests;
