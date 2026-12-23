//! The selectable texts of tool cards and notices. A card has many (its
//! command, output, each path it lists), so each takes the next free slot of
//! the row while the card is built, from top to bottom.
//!
//! What copying gives comes from what was painted (`cards.rs`), so a section
//! that is built but not shown never ends up in it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, CursorStyle, Global, IntoElement, SharedString, StyledText, TextLayout,
};
use nerve_ui::selection::{Rows, Selectable, SourceMap, TextKind, TextSlot, current_row};

use crate::markdown::{MarkdownDoc, RenderOptions};

/// Slots set aside for each member of a fold, so opening one leaves the
/// others' slots (and a selection in them) alone.
const PER_MEMBER: u32 = 10_000;
/// Slots set aside for each part of a card built out of order.
const PER_PART: u32 = PER_MEMBER / 4;

/// The next free slot; `None` where texts stay out of the selection.
#[derive(Clone, Default)]
struct Slots(Rc<Cell<Option<u32>>>);

impl Global for Slots {}

fn set(next: Option<u32>, cx: &mut App) -> Option<u32> {
    cx.default_global::<Slots>().0.replace(next)
}

/// Builds the card of a row, whose texts take slots from 0.
pub fn card<R>(cx: &mut App, build: impl FnOnce(&mut App) -> R) -> R {
    let before = set(Some(0), cx);
    let out = build(cx);
    set(before, cx);
    out
}

/// Builds member `ix` of a fold.
pub fn member<R>(ix: usize, cx: &mut App, build: impl FnOnce(&mut App) -> R) -> R {
    let before = set(Some(ix as u32 * PER_MEMBER), cx);
    let out = build(cx);
    set(before, cx);
    out
}

/// Builds a card on its way out, which is not selectable.
pub fn none<R>(cx: &mut App, build: impl FnOnce(&mut App) -> R) -> R {
    let before = set(None, cx);
    let out = build(cx);
    set(before, cx);
    out
}

/// Builds a part of a card out of order: it is shown below everything built
/// without this, and below the parts with a lower `place` (from 1).
pub fn below<R>(place: u32, cx: &App, build: impl FnOnce() -> R) -> R {
    let next = cx.try_global::<Slots>().map(|s| s.0.clone());
    let before = next.as_ref().and_then(|n| n.get());
    if let (Some(next), Some(at)) = (&next, before) {
        next.set(Some(at + place * PER_PART));
    }
    let out = build();
    if let Some(next) = next {
        next.set(before);
    }
    out
}

/// The first of `count` slots of the card being built.
pub fn take(count: usize, cx: &App) -> Option<u32> {
    current_row(cx)?;
    let next = &cx.try_global::<Slots>()?.0;
    let slot = next.get()?;
    next.set(Some(slot + count as u32));
    Some(slot)
}

/// A slot for a text that starts a new block of the copy.
pub fn block(cx: &App) -> Option<TextSlot> {
    TextSlot::current(cx, take(1, cx)?)
}

/// `element`, which draws `text` through `layout`, in `slot`. `base` is where
/// `text` starts in its source.
pub fn join(
    element: AnyElement,
    layout: TextLayout,
    slot: Option<TextSlot>,
    kind: TextKind,
    text: SharedString,
    base: usize,
    rows: Option<Rows>,
) -> AnyElement {
    let Some(slot) = slot else {
        return element;
    };
    let map = SourceMap::identity(text.len(), base);
    Selectable::new(element, layout, slot, kind, text, map)
        .rows(rows)
        .into_any_element()
}

/// A paragraph of a card.
pub fn text(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let text = text.into();
    let styled = StyledText::new(text.clone());
    let layout = styled.layout().clone();
    join(
        styled.into_any_element(),
        layout,
        block(cx),
        TextKind::Prose,
        text,
        0,
        None,
    )
}

/// Line `ix` of a list in a card; with `link`, one that opens on click.
pub fn line(ix: usize, text: impl Into<SharedString>, link: bool, cx: &App) -> AnyElement {
    let text = text.into();
    let styled = StyledText::new(text.clone());
    let layout = styled.layout().clone();
    let Some(mut slot) = block(cx) else {
        return styled.into_any_element();
    };
    slot.tight = ix > 0;
    let map = SourceMap::identity(text.len(), 0);
    Selectable::new(
        styled.into_any_element(),
        layout,
        slot,
        TextKind::Prose,
        text,
        map,
    )
    .cursor(if link {
        CursorStyle::PointingHand
    } else {
        CursorStyle::IBeam
    })
    .into_any_element()
}

/// Markdown in a card.
pub fn markdown(doc: &MarkdownDoc, cx: &App) -> AnyElement {
    doc.render_with(
        RenderOptions {
            slot: take(1, cx),
            ..RenderOptions::default()
        },
        cx,
    )
}

#[cfg(test)]
#[path = "tests/slots.rs"]
mod tests;
