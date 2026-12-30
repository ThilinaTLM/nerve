//! GFM tables as a grid: header, zebra rows and wrapping cells. A table is
//! exactly as wide as the message or preview it is in and never scrolls.
//! Mirrors the `.table-scroll` styles of `Markdown.svelte`.
//!
//! The column widths depend on the width of the table
//! ([`super::column_widths`]), which is known only during layout. So the grid
//! is one element that picks the widths when it is measured, takes its height
//! from the shaped cells, and lays its rows out with both.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, FontId, GlobalElementId, Hsla,
    InspectorElementId, InteractiveElement, IntoElement, LayoutId, ParentElement, Pixels,
    SharedString, Style, Styled, TextRun, Window, div, prelude::FluentBuilder, px, relative, rems,
    size,
};
use icu_segmenter::LineSegmenter;
use nerve_ui::style::radius;
use nerve_ui::{ActiveTheme, StyledExt, TextRole};

use super::column_widths::{Cell, Word, solve};
use super::parse::{Align, Table};
use super::render::{InlineBase, Walk, framed, inline, runs};

/// Cell padding: `spacing * 2` by `spacing * 2.5`.
const CELL_PADDING_Y: f32 = 0.5;
const CELL_PADDING_X: f32 = 0.625;
/// The lines between rows and columns.
const BORDER: Pixels = px(1.);
/// Room for what summing glyph advances misses (kerning, rounding), in rems.
const SLOP: f32 = 1. / 8.;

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

/// What a table keeps between renders. Derived from the cells, so it takes no
/// part in comparisons.
#[derive(Clone, Debug, Default)]
pub struct TableLayout(OnceCell<Rc<Texts>>);

impl PartialEq for TableLayout {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for TableLayout {}

/// The texts of a table, as they are shaped and as they wrap.
#[derive(Debug)]
struct Texts {
    /// The header, then the rows.
    rows: Vec<Vec<(SharedString, Vec<TextRun>)>>,
    /// The words of each column's cells.
    columns: Vec<Vec<Cell>>,
    /// The last result, for its width and rem size.
    solved: RefCell<Option<(Pixels, Pixels, Rc<Solved>)>>,
}

#[derive(Debug)]
struct Solved {
    columns: Vec<Pixels>,
    rows: Vec<Pixels>,
}

/// The words of `text`, split where gpui may wrap it. Sums glyph advances (no
/// kerning), which is close enough to choose widths.
fn words(text: &str, runs: &[TextRun], cx: &App) -> Cell {
    let font_size = px(TextRole::Ui.size().0 * MEASURE_REM);
    let system = cx.text_system();
    let advance = |ch: char, id: FontId| {
        ADVANCES.with_borrow_mut(|advances| {
            *advances.entry((id, ch)).or_insert_with(|| {
                system
                    .advance(id, font_size, ch)
                    .map_or(0., |a| a.width.as_f32() / MEASURE_REM)
            })
        })
    };
    // Each styled segment in its own font (inline code is monospace).
    let mut fonts = runs.iter().scan(0, |end, run| {
        *end += run.len;
        Some((*end, system.resolve_font(&run.font)))
    });
    let mut font = fonts.next();
    let mut breaks = LineSegmenter::new_for_non_complex_scripts(Default::default())
        .segment_str(text)
        .filter(|at| *at > 0)
        .peekable();
    let mut words = Vec::new();
    let mut word = Word::default();
    for (at, ch) in text.char_indices() {
        if breaks.next_if(|next| *next <= at).is_some() {
            words.push(std::mem::take(&mut word));
        }
        while font.is_some_and(|(end, _)| end <= at) {
            font = fonts.next();
        }
        let Some((_, id)) = font else { break };
        match ch {
            '\n' => word.ends_line = true,
            ' ' => word.space += advance(ch, id),
            _ => {
                // Spaces inside a word count as part of it.
                word.width += std::mem::take(&mut word.space) + advance(ch, id);
            }
        }
    }
    words.push(word);
    words
}

impl Texts {
    fn new(table: &Table, columns: usize, base: &InlineBase, cx: &App) -> Self {
        let rows: Vec<Vec<_>> = std::iter::once(&table.header)
            .chain(&table.rows)
            .map(|row| {
                (0..columns)
                    .map(|column| {
                        let Some(cell) = row.get(column) else {
                            return Default::default();
                        };
                        let (cell, _) = framed(cell, true, cx);
                        let runs = runs(&cell, base, cx);
                        (SharedString::from(cell.text.clone()), runs)
                    })
                    .collect()
            })
            .collect();
        let columns = (0..columns)
            .map(|column| {
                rows.iter()
                    .map(|row: &Vec<(SharedString, Vec<TextRun>)>| {
                        let (text, runs) = &row[column];
                        words(text, runs, cx)
                    })
                    .collect()
            })
            .collect();
        Self {
            rows,
            columns,
            solved: RefCell::default(),
        }
    }

    /// The columns and row heights of the table at `width`.
    fn solve(&self, width: Pixels, window: &Window) -> Rc<Solved> {
        let rem = window.rem_size();
        if let Some((at, size, solved)) = &*self.solved.borrow()
            && (*at, *size) == (width, rem)
        {
            return solved.clone();
        }
        let around = rems(CELL_PADDING_X * 2.).to_pixels(rem) + BORDER;
        let count = self.columns.len() as f32;
        let text = width - around * count;
        let widths = solve(&self.columns, text / rem - SLOP * count);
        // Whole pixels that add up to the width.
        let mut end = 0.;
        let mut edge = px(0.);
        let columns: Vec<Pixels> = widths
            .iter()
            .enumerate()
            .map(|(ix, text)| {
                end += f32::from(rems(text + SLOP).to_pixels(rem) + around);
                let next = if ix + 1 == widths.len() {
                    width
                } else {
                    px(end).round().min(width)
                };
                let column = next - edge;
                edge = next;
                column
            })
            .collect();
        let line_height = TextRole::Ui.line_height().to_pixels(rem);
        let font_size = TextRole::Ui.size().to_pixels(rem);
        let padding = rems(CELL_PADDING_Y * 2.).to_pixels(rem);
        let last = self.rows.len() - 1;
        let rows = self
            .rows
            .iter()
            .enumerate()
            .map(|(ix, row)| {
                let text = row
                    .iter()
                    .zip(&columns)
                    .map(|((text, runs), column)| {
                        let wrap = (*column - around).max(px(1.));
                        let lines = window.text_system().shape_text(
                            text.clone(),
                            font_size,
                            runs,
                            Some(wrap),
                            None,
                        );
                        lines.map_or(px(0.), |lines| {
                            lines
                                .iter()
                                .map(|line| line.size(line_height).height)
                                .fold(px(0.), |sum, height| sum + height)
                        })
                    })
                    .fold(line_height, Pixels::max);
                let line = if ix < last { BORDER } else { px(0.) };
                (text + padding + line).ceil()
            })
            .collect();
        let solved = Rc::new(Solved { columns, rows });
        *self.solved.borrow_mut() = Some((width, rem, solved.clone()));
        solved
    }
}

pub fn render(table: &Table, at: usize, walk: Walk) -> AnyElement {
    let c = &walk.cx.theme().colors;
    let columns = table.aligns.len().max(table.header.len()).max(1);
    let base_body = InlineBase::body(walk.cx);
    let base_head = InlineBase {
        color: c.text.muted,
        weight: gpui::FontWeight::NORMAL,
        italic: false,
    };
    let texts = table
        .layout
        .0
        .get_or_init(|| Rc::new(Texts::new(table, columns, &base_body, walk.cx)));

    let cells = std::iter::once(&table.header)
        .chain(&table.rows)
        .enumerate()
        .map(|(row, cells)| {
            let base = if row == 0 { &base_head } else { &base_body };
            (0..columns)
                .map(|column| {
                    let align = table.aligns.get(column).copied().unwrap_or(Align::Left);
                    let id = walk.id("md-cell", at * 4096 + row * 64 + column);
                    div()
                        .flex_none()
                        // The same room for text in every column.
                        .border_l_1()
                        .border_color(if column > 0 {
                            faded(c.border.default, 0.5)
                        } else {
                            gpui::transparent_black()
                        })
                        .px(rems(CELL_PADDING_X))
                        .py(rems(CELL_PADDING_Y))
                        .text_role(TextRole::Ui)
                        .when(align == Align::Center, |el| el.text_center())
                        .when(align == Align::Right, |el| el.text_right())
                        .children(
                            cells
                                .get(column)
                                .map(|text| inline(text, Walk { cell: true, ..walk }, id, base)),
                        )
                })
                .collect()
        })
        .collect();

    div()
        .id(walk.id("md-table", at))
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .border_1()
        .border_color(faded(c.border.default, 0.7))
        .rounded(radius::MD)
        .bg(faded(c.surface.card, 0.6))
        .child(Grid {
            texts: texts.clone(),
            cells,
        })
        .into_any_element()
}

/// The rows of a table, sized during layout.
struct Grid {
    texts: Rc<Texts>,
    /// The cells of the header, then of the rows, without their widths.
    cells: Vec<Vec<gpui::Div>>,
}

impl Grid {
    fn rows(&mut self, solved: &Solved, cx: &App) -> AnyElement {
        let c = &cx.theme().colors;
        let last = self.cells.len() - 1;
        let rows = std::mem::take(&mut self.cells).into_iter().enumerate();
        div()
            .v_flex()
            .size_full()
            .children(rows.map(|(ix, cells)| {
                div()
                    .flex()
                    .flex_none()
                    .w_full()
                    .h(solved.rows[ix])
                    .when(ix < last, |el| el.border_b_1())
                    .map(|el| match ix {
                        0 => el
                            .bg(c.surface.card)
                            .border_color(faded(c.border.default, 0.8)),
                        _ => el
                            .when(ix % 2 == 1, |el| el.bg(faded(c.element.background, 0.35)))
                            .border_color(faded(c.border.default, 0.5)),
                    })
                    .children(
                        (cells.into_iter().zip(&solved.columns))
                            .map(|(cell, width)| cell.w(*width)),
                    )
            }))
            .into_any_element()
    }
}

impl Element for Grid {
    type RequestLayoutState = ();
    type PrepaintState = AnyElement;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let texts = self.texts.clone();
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            // Asked how narrow or wide it could be, a table has no wish.
            let Some(width) = width else {
                return size(px(0.), px(0.));
            };
            let rows = &texts.solve(width.floor(), window).rows;
            size(width, rows.iter().fold(px(0.), |sum, row| sum + *row))
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let solved = self.texts.solve(bounds.size.width.floor(), window);
        let mut rows = self.rows(&solved, cx);
        rows.prepaint_as_root(bounds.origin, bounds.size.map(Into::into), window, cx);
        rows
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        rows: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        rows.paint(window, cx);
    }
}
