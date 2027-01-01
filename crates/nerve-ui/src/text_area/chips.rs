//! The chips of a [`TextArea`]: how they are drawn, and switching a mention
//! between its chip and its text.
//!
//! A shaped line has one font size, so a chip's smaller label is shaped by
//! itself and painted over no-break spaces that keep its room in the line.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, Font, FontFeatures, Hsla, MouseDownEvent, PaintQuad, Pixels,
    Point, ShapedLine, SharedString, TextRun, TextStyle, Window, div, point, prelude::*, px, quad,
    rems, size,
};

use super::{Layout, SELECTING, TextArea, TextAreaEvent, ToggleChip};
use crate::components::Tooltip;
use crate::style::TextRole;
use crate::text_atoms::{self, Atom, NBSP, shorten};
use crate::theme::ActiveTheme;

/// Space around a chip, and in it: before the icon, between the icon and the
/// label, after the label.
const MARGIN: Pixels = px(1.);
const LEFT: Pixels = px(5.);
const GAP: Pixels = px(4.);
const RIGHT: Pixels = px(6.);
/// The widest chip, in rem.
const MAX_WIDTH: f32 = 22.;
/// Characters a label keeps however narrow the field is.
const MIN_LABEL: usize = 4;

/// A chip's label in its own size, and the spaces that keep room for the chip.
pub(super) struct ChipLabel {
    line: ShapedLine,
    /// Right-aligned in `width`.
    detail: Option<ShapedLine>,
    /// Of the label and the detail together.
    width: Pixels,
    pub spaces: usize,
}

/// A chip icon: bounds, asset path and colour.
pub(super) type ChipIcon = (Bounds<Pixels>, SharedString, Hsla);

/// What to paint for the chips, in window coordinates.
#[derive(Default)]
pub(super) struct Painted {
    pub boxes: Vec<PaintQuad>,
    pub icons: Vec<ChipIcon>,
    pub labels: Vec<(Point<Pixels>, ShapedLine)>,
    /// The part of the text each chip stands for, and its place, one line high.
    pub bounds: Vec<(Range<usize>, Bounds<Pixels>)>,
}

/// The labels of `atoms`, shortened to fit a field `width` wide.
pub(super) fn labels(
    atoms: &[Atom],
    style: &TextStyle,
    width: Option<Pixels>,
    window: &Window,
) -> Vec<ChipLabel> {
    if atoms.is_empty() {
        return Vec::new();
    }
    let rem = window.rem_size();
    let shape_in = |font: Font, text: SharedString, size: Pixels| {
        let run = TextRun {
            len: text.len(),
            font,
            color: style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().shape_line(text, size, &[run], None)
    };
    let shape = |text, size| shape_in(style.font(), text, size);
    // Digits of one width, so that a running time does not jitter.
    let shape_live = |text: SharedString, size| {
        let mut font = style.font();
        font.features = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
        shape_in(font, text, size)
    };
    let small = TextRole::Ui.size().to_pixels(rem);
    let space = shape(NBSP.to_string().into(), style.font_size.to_pixels(rem))
        .width()
        .max(px(1.));
    let around = MARGIN * 2. + LEFT + small + GAP + RIGHT;
    let max = rems(MAX_WIDTH).to_pixels(rem);
    // Rounding up to whole spaces must not make the chip wrap.
    let room = width.map_or(max, |w| w.min(max)) - around - space;
    let label = |atom: &Atom, room: Pixels| {
        // A line break would end the shaped line.
        let text = atom.label.replace(char::is_whitespace, " ");
        let whole = shape(text.clone().into(), small);
        if whole.width() <= room {
            return whole;
        }
        let (mut fits, mut too_long) = (MIN_LABEL, text.chars().count());
        while fits + 1 < too_long {
            let keep = (fits + too_long) / 2;
            if shape(shorten(&text, keep), small).width() <= room {
                fits = keep;
            } else {
                too_long = keep;
            }
        }
        shape(shorten(&text, fits), small)
    };
    atoms
        .iter()
        .map(|atom| {
            let (mut detail, mut taken, mut least) = (None, Pixels::ZERO, Pixels::ZERO);
            if let Some(live) = &atom.live {
                let (label, detail_text) = &live.widest;
                // Made of the same parts as what is drawn, so that it holds
                // for every font and UI size.
                least = (shape(label.clone(), small).width()
                    + GAP
                    + shape_live(detail_text.clone(), small).width())
                .min(room);
                if !live.detail.is_empty() {
                    let line = shape_live(live.detail.clone(), small);
                    taken = GAP + line.width();
                    detail = Some(line);
                }
            }
            let line = label(atom, room - taken);
            let width = (line.width() + taken).max(least);
            let spaces = ((width + around) / space).ceil() as usize;
            ChipLabel {
                line,
                detail,
                width,
                spaces,
            }
        })
        .collect()
}

/// Places the chips of `layout`; `labels` belong to `atoms`.
pub(super) fn paint_chips(
    layout: &Layout,
    atoms: &[Atom],
    labels: Vec<ChipLabel>,
    cx: &App,
) -> Painted {
    let colors = &cx.theme().colors;
    let line_height = layout.line_height;
    let origin = layout.bounds.origin;
    let mut painted = Painted::default();
    for (mapped, label) in layout.map.atoms.iter().zip(labels) {
        let ChipLabel {
            line: label,
            detail,
            width: label_width,
            ..
        } = label;
        let Some(atom) = atoms.get(mapped.ix) else {
            continue;
        };
        let (Some(mut start), Some(end), Some((_, _, line))) = (
            layout.position_for_display(mapped.display.start),
            layout.position_for_display(mapped.display.end),
            (layout.lines.iter().rev()).find(|(at, _, _)| *at <= mapped.display.start),
        ) else {
            continue;
        };
        // A chip that starts a wrapped row reports the previous row's end.
        if let Some(next) = layout.position_for_display(mapped.display.start + NBSP.len_utf8())
            && next.y > start.y
        {
            start = point(Pixels::ZERO, next.y);
        }
        let small = label.font_size;
        let height = small + px(6.);
        let icon_size = small * 0.9;
        let content = LEFT + small + GAP + label_width + RIGHT;
        let width = (end.x - start.x - MARGIN * 2.).max(content);
        let x = start.x + MARGIN;
        // Lowercase letters sit low in the line, so the box does too.
        let y = start.y + (line_height - height) / 2. + px(1.);
        // What rounding up to whole spaces added goes to both sides.
        let icon_x = x + (width - content) / 2. + LEFT;
        // Both sizes of text stand on one baseline.
        let body = &line.unwrapped_layout;
        let drop = ((body.ascent - body.descent) - (label.ascent - label.descent)) / 2.;
        painted.boxes.push(quad(
            Bounds::new(origin + point(x, y), size(width, height)),
            px(4.),
            colors.element.background,
            px(1.),
            colors.border.default,
            Default::default(),
        ));
        painted.icons.push((
            Bounds::new(
                origin + point(icon_x, y + (height - icon_size) / 2.),
                size(icon_size, icon_size),
            ),
            SharedString::from(atom.icon.path()),
            atom.icon_color.hsla(cx),
        ));
        let label_x = icon_x + small + GAP;
        painted
            .labels
            .push((origin + point(label_x, start.y + drop), label));
        if let Some(detail) = detail {
            let x = label_x + label_width - detail.width();
            painted
                .labels
                .push((origin + point(x, start.y + drop), detail));
        }
        // The dictation chip stands for no text.
        if !atom.range.is_empty() {
            painted.bounds.push((
                atom.range.clone(),
                Bounds::new(origin + point(x, start.y), size(width, line_height)),
            ));
        }
    }
    painted
}

/// Areas over the chips that show their `titles` on hover.
pub(super) fn hovers(
    titles: Vec<(SharedString, Bounds<Pixels>)>,
    editable: bool,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    titles
        .into_iter()
        .enumerate()
        .map(|(ix, (title, bounds))| {
            let text = if editable {
                format!("{title}\nDouble-click to edit")
            } else {
                title.to_string()
            };
            let mut hover = div()
                .id(("chip", ix))
                .w(bounds.size.width)
                .h(bounds.size.height)
                .when(editable, |el| el.cursor_pointer())
                .tooltip(Tooltip::text(text))
                .into_any_element();
            hover.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
            hover
        })
        .collect()
}

impl TextArea {
    /// Lets the user open a chip as its text (a double-click, F2 or the menu),
    /// and makes mentions chips again once the caret leaves them.
    pub fn edit_chips_as_text(mut self) -> Self {
        self.chips_as_text = true;
        self
    }

    /// The chip that is selected, or that the caret is beside.
    pub(super) fn chip_at_caret(&self) -> Option<Range<usize>> {
        let selected = &self.selected_range;
        let find = |hit: &dyn Fn(&Range<usize>) -> bool| {
            (self.atoms.iter().map(|a| &a.range).find(|r| hit(r))).cloned()
        };
        if !selected.is_empty() {
            return find(&|r| r == selected);
        }
        find(&|r| r.end == selected.end).or_else(|| find(&|r| r.start == selected.end))
    }

    /// Mentions that show as text.
    fn plain_mentions(&self) -> Vec<Atom> {
        if !self.chips_as_text {
            return Vec::new();
        }
        let mut found = self.recognize(&self.content, 0);
        found.retain(|m| !self.atoms.iter().any(|a| a.range == m.range));
        found
    }

    fn touches_selection(&self, range: &Range<usize>) -> bool {
        self.selected_range.start <= range.end && range.start <= self.selected_range.end
    }

    /// The mention shown as text that the caret or selection touches.
    pub(super) fn mention_at_caret(&self) -> Option<Atom> {
        (self.plain_mentions().into_iter()).find(|m| self.touches_selection(&m.range))
    }

    /// Makes mentions chips that the caret is not in, or `all` of them. The
    /// text stays the same, so this is neither an edit nor an undo step.
    pub(super) fn settle_mentions(&mut self, all: bool, cx: &mut Context<Self>) {
        // An input method is still composing.
        if self.marked_range.is_some() {
            return;
        }
        let mut left = self.plain_mentions();
        left.retain(|m| all || !self.touches_selection(&m.range));
        if !left.is_empty() {
            text_atoms::add(&mut self.atoms, left, 0);
            cx.notify();
        }
    }

    /// Shows the chip over `range` as its text, with the caret at its end.
    fn chip_to_text(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.atoms.retain(|a| a.range != range);
        // Not reported as a move: that would open the completion popup, which
        // takes the next Enter or Escape.
        self.place_caret(range.end, cx);
    }

    /// Shows the mention at the caret as a chip, with the caret after it.
    /// Returns whether there was one.
    pub(super) fn mention_to_chip(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(mention) = self.mention_at_caret() else {
            return false;
        };
        let end = mention.range.end;
        text_atoms::add(&mut self.atoms, vec![mention], 0);
        self.place_caret(end, cx);
        // A popup that completes the mention closes.
        cx.emit(TextAreaEvent::CursorMoved);
        true
    }

    fn place_caret(&mut self, at: usize, cx: &mut Context<Self>) {
        self.selected_range = at..at;
        self.selection_reversed = false;
        self.goal_x = None;
        self.coalesce_typing = false;
        self.reported_cursor = at;
        self.reveal_pending = true;
        self.menu = None;
        cx.notify();
    }

    pub(super) fn toggle_chip(&mut self, _: &ToggleChip, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || !self.chips_as_text {
            return cx.propagate();
        }
        if let Some(chip) = self.chip_at_caret() {
            self.chip_to_text(chip, cx);
        } else if !self.mention_to_chip(cx) {
            cx.propagate();
        }
    }

    /// A click on a chip selects it and a double-click opens its text.
    /// Returns whether it was on one.
    pub(super) fn click_chip(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        if !self.chips_as_text || self.disabled || event.modifiers.shift || event.click_count > 2 {
            return false;
        }
        let Some(chip) = self.layout.as_ref().and_then(|layout| {
            (layout.chips.iter())
                .find(|(_, bounds)| bounds.contains(&event.position))
                .map(|(range, _)| range.clone())
        }) else {
            return false;
        };
        if event.click_count == 2 {
            self.chip_to_text(chip, cx);
            return true;
        }
        self.is_selecting = true;
        SELECTING.set(true);
        // A drag goes on from the whole chip, by words.
        self.pressed_unit = Some((chip.clone(), 2));
        self.selected_range = chip;
        self.selection_reversed = false;
        self.report_cursor(cx);
        cx.notify();
        true
    }

    /// The hover text of the chips at `bounds`; none under an open menu.
    pub(super) fn chip_titles(
        &self,
        bounds: &[(Range<usize>, Bounds<Pixels>)],
    ) -> Vec<(SharedString, Bounds<Pixels>)> {
        if self.menu.is_some() {
            return Vec::new();
        }
        (bounds.iter())
            .filter_map(|(range, bounds)| {
                let atom = self.atoms.iter().find(|a| a.range == *range)?;
                Some((atom.title.clone()?, *bounds))
            })
            .collect()
    }

    /// Ends the edit of a mention when the focus goes to another part of the
    /// window. Not when it goes to the field's own menu, or when the user
    /// switches to another window, maybe to copy a path.
    pub(super) fn watch_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.chips_as_text || self.focus_out.is_some() {
            return;
        }
        let handle = self.focus_handle.clone();
        self.focus_out = Some(cx.on_focus_out(&handle, window, |this, _, window, cx| {
            if this.menu.is_none() && window.is_window_active() {
                // This runs while the window draws, when a change does not
                // cause another draw.
                cx.defer_in(window, |this, _, cx| this.settle_mentions(true, cx));
            }
        }));
    }
}

#[cfg(test)]
#[path = "tests/chips.rs"]
mod tests;
