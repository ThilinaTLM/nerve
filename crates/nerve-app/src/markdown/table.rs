//! GFM tables as a grid: header, zebra rows, wrapping cells, and horizontal
//! scrolling when the columns are wider than the message. Mirrors the
//! `.table-scroll` styles of `Markdown.svelte`.
//!
//! gpui has no auto table layout, so each column's natural width (its widest
//! cell on one line) and its narrowest (its longest word) are measured, and
//! every row is a flex row whose cells share that column's basis, growth and
//! minimum. As in `table-layout: auto`, columns start at their natural width;
//! spare width goes to them in proportion to that width, and a shortfall is
//! taken in proportion to how far each can wrap (natural minus narrowest), so
//! short columns stay on one line while long text wraps down to its longest
//! word. Beyond that the table scrolls.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{
    AnyElement, App, Font, FontId, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, rems,
};
use nerve_ui::style::{FONT_SANS, radius};
use nerve_ui::{ActiveTheme, StyledExt, TextRole};

use super::parse::{Align, Inline, Table};
use super::render::{InlineBase, Walk, framed, inline, runs};

/// Cell padding: `spacing * 2` by `spacing * 2.5`.
const CELL_PADDING_Y: f32 = 0.5;
const CELL_PADDING_X: f32 = 0.625;
const BORDER: f32 = 1. / 16.;

fn faded(mut color: Hsla, alpha: f32) -> Hsla {
    color.a *= alpha;
    color
}

/// The pixel size of a cell's text at the default UI scale; widths convert to
/// rems, so a different UI size scales them with the text.
const MEASURE_REM: f32 = 16.;

thread_local! {
    /// Glyph advances in rems. Asking the text system for each character of a
    /// large table takes tens of milliseconds, and a streaming table is
    /// measured again whenever it grows.
    static ADVANCES: RefCell<HashMap<(FontId, char), f32>> = RefCell::default();
}

/// Natural (one line) and minimum (longest word) width of a column, in rems,
/// without the cell padding. Sums glyph advances (no kerning), which is close
/// enough to size a flex basis.
fn measure(cells: &[&Inline], base: &InlineBase, cx: &App) -> (f32, f32) {
    let font_size = px(TextRole::Ui.size().0 * MEASURE_REM);
    let system = cx.text_system();
    let width = |text: &str, font: &Font| -> f32 {
        let id = system.resolve_font(font);
        ADVANCES.with_borrow_mut(|advances| {
            text.chars()
                .map(|ch| {
                    *advances.entry((id, ch)).or_insert_with(|| {
                        system
                            .advance(id, font_size, ch)
                            .map_or(0., |a| a.width.as_f32() / MEASURE_REM)
                    })
                })
                .sum()
        })
    };
    let sans = Font {
        family: FONT_SANS.into(),
        ..Font::default()
    };
    let (mut natural, mut minimum) = (0f32, 0f32);
    for cell in cells {
        let cell = &*framed(cell);
        let flat = cell.text.replace('\n', " ");
        // Each styled segment in its own font (inline code is monospace).
        let mut at = 0;
        let mut line = 0.;
        for run in runs(cell, base, cx) {
            line += width(&flat[at..at + run.len], &run.font);
            at += run.len;
        }
        natural = natural.max(line);
        for word in flat.split_whitespace() {
            minimum = minimum.max(width(word, &sans));
        }
    }
    (natural, minimum)
}

pub fn render(table: &Table, at: usize, walk: Walk) -> AnyElement {
    let c = &walk.cx.theme().colors;
    let columns = table.aligns.len().max(table.header.len()).max(1);
    let line = faded(c.border.default, 0.5);
    let header_line = faded(c.border.default, 0.8);
    let header_bg = c.surface.card;
    let stripe = faded(c.element.background, 0.35);
    let last_row = table.rows.len().saturating_sub(1);

    let base_body = InlineBase::body(walk.cx);
    let base_head = InlineBase {
        color: c.text.muted,
        weight: gpui::FontWeight::NORMAL,
        italic: false,
    };
    let padding = CELL_PADDING_X * 2.;
    let widths = table.widths.0.get_or_init(|| {
        (0..columns)
            .map(|column| {
                let mut cells: Vec<&Inline> = table.header.get(column).into_iter().collect();
                cells.extend(table.rows.iter().filter_map(|row| row.get(column)));
                let (natural, minimum) = measure(&cells, &base_body, walk.cx);
                // A rem sixteenth for the cell's 1px left border.
                (natural + padding + BORDER, minimum + padding + BORDER)
            })
            .collect()
    });

    let cell = |content: Option<&Inline>, body_row: Option<usize>, column: usize| {
        let header = body_row.is_none();
        let row = body_row.unwrap_or(0);
        let base = if header { &base_head } else { &base_body };
        let align = table.aligns.get(column).copied().unwrap_or(Align::Left);
        let id = walk.id(
            "md-cell",
            at * 4096 + body_row.map_or(0, |r| r + 1) * 64 + column,
        );
        let (natural, minimum) = widths[column];
        div()
            .flex_grow(natural)
            // Flex shrinks in proportion to `shrink * basis`.
            .flex_shrink((natural - minimum) / natural)
            .flex_basis(rems(natural))
            // Explicit: text's automatic minimum would be its whole line.
            .min_w(rems(minimum))
            .px(rems(CELL_PADDING_X))
            .py(rems(CELL_PADDING_Y))
            .text_role(TextRole::Ui)
            .when(column > 0, |el| el.border_l_1().border_color(line))
            .when(header, |el| el.bg(header_bg))
            .when(!header, |el| {
                el.when(row.is_multiple_of(2), |el| el.bg(stripe))
            })
            .when(align == Align::Center, |el| el.text_center())
            .when(align == Align::Right, |el| el.text_right())
            .children(content.map(|text| inline(text, walk, id, base)))
    };

    let row_line = |header: bool, last: bool| {
        div()
            .h_flex()
            .items_stretch()
            .w_full()
            .when(header, |el| el.border_b_1().border_color(header_line))
            .when(!header && !last, |el| el.border_b_1().border_color(line))
    };

    let mut rows = Vec::with_capacity(table.rows.len() + 1);
    rows.push(
        row_line(true, false)
            .children((0..columns).map(|column| cell(table.header.get(column), None, column))),
    );
    for (row, cells_in_row) in table.rows.iter().enumerate() {
        rows.push(row_line(false, row == last_row).children(
            (0..columns).map(|column| cell(cells_in_row.get(column), Some(row), column)),
        ));
    }

    div()
        .id(walk.id("md-table", at))
        .w_full()
        .min_w_0()
        .overflow_x_scroll()
        // Otherwise a vertical wheel over the table scrolls it sideways.
        .restrict_scroll_to_axis()
        .border_1()
        .border_color(faded(c.border.default, 0.7))
        .rounded(radius::MD)
        .bg(faded(c.surface.card, 0.6))
        // At least as wide as every column at its narrowest, so the scroll
        // area sees the overflow.
        .child(
            div()
                .v_flex()
                .w_full()
                .min_w(rems(widths.iter().map(|(_, minimum)| minimum).sum::<f32>()))
                .children(rows),
        )
        .into_any_element()
}
