//! Text selection on a page that is laid out whole (the issue and pull request
//! tabs), through [`RowSelect`]. While the page renders, each of its texts
//! joins a [`Region`] from top to bottom. The header and the scrolling body
//! are regions of their own, so that dragging over the header never scrolls
//! the body; one of them has the selection at a time.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClipboardItem, Context, IntoElement, KeyDownEvent, ScrollHandle, SharedString,
    StyledText, Window,
};
use nerve_ui::selection::{
    Pointer, PointerHandler, PointerLayer, RowScope, Selectable, SourceMap, TextKind, TextSlot,
    set_current_row,
};

use super::row_select::{KeyAction, RowSelect, SelectRows};
use super::transcript::copy::{Source, SourceKind, assemble};
use crate::markdown::{MarkdownDoc, RenderOptions};

/// The page's Markdown texts, by the key they joined with.
type Docs = HashMap<String, MarkdownDoc>;

/// A text of the last render. Its index is its row in the selection.
struct Text {
    key: SharedString,
    /// `None`: the Markdown document with this key.
    plain: Option<SharedString>,
}

#[derive(Default)]
struct Texts(Vec<Text>);

impl SelectRows for Texts {
    type Key = SharedString;

    fn key_at(&self, row: usize) -> Option<SharedString> {
        self.0.get(row).map(|text| text.key.clone())
    }

    fn row_of(&self, key: &SharedString) -> Option<usize> {
        self.0.iter().position(|text| text.key == *key)
    }
}

/// Texts that one drag can select across.
pub struct Region {
    select: RowSelect<SharedString>,
    texts: RefCell<Texts>,
}

impl Region {
    fn new() -> Self {
        Self {
            select: RowSelect::new(),
            texts: RefCell::default(),
        }
    }

    fn join(&self, key: SharedString, plain: Option<SharedString>) -> RowScope {
        let texts = &mut self.texts.borrow_mut().0;
        texts.push(Text { key, plain });
        RowScope {
            host: self.select.host.clone(),
            row: texts.len() - 1,
        }
    }

    /// A plain text. `key` names it across renders, uniquely in the region.
    pub fn text(&self, key: impl Into<SharedString>, text: impl Into<SharedString>) -> AnyElement {
        let text = text.into();
        self.styled(key, text.clone(), StyledText::new(text))
    }

    /// `text` as drawn by `styled`.
    pub fn styled(
        &self,
        key: impl Into<SharedString>,
        text: SharedString,
        styled: StyledText,
    ) -> AnyElement {
        if text.is_empty() {
            return styled.into_any_element();
        }
        let slot = TextSlot {
            scope: self.join(key.into(), Some(text.clone())),
            slot: 0,
            tight: false,
        };
        let layout = styled.layout().clone();
        let map = SourceMap::identity(text.len(), 0);
        Selectable::new(
            styled.into_any_element(),
            layout,
            slot,
            TextKind::Prose,
            text,
            map,
        )
        .into_any_element()
    }

    /// The document `key` of the page's [`Docs`].
    pub fn markdown(&self, key: &str, doc: &MarkdownDoc, cx: &mut App) -> AnyElement {
        let scope = self.join(key.to_string().into(), None);
        set_current_row(cx, Some(scope));
        let options = RenderOptions {
            slot: Some(0),
            ..RenderOptions::default()
        };
        let element = doc.render_with(options, cx);
        set_current_row(cx, None);
        element
    }

    fn selected_text(&self, docs: &Docs) -> Option<String> {
        let texts = self.texts.borrow();
        let range = self.select.range(&*texts)?;
        let plain = |row: usize| texts.0[row].plain.is_some();
        let sources: Vec<Source> = (range.start.row..=range.end.row)
            .filter_map(|row| {
                let text = texts.0.get(row)?;
                let (source, kind) = match &text.plain {
                    Some(plain) => (plain.to_string(), SourceKind::Plain),
                    None => {
                        let doc = docs.get(text.key.as_ref())?;
                        (doc.source().to_string(), SourceKind::Markdown)
                    }
                };
                Some(Source {
                    row,
                    slot: 0,
                    // Blank lines set a document apart from the texts around it.
                    tight: row > 0 && plain(row) && plain(row - 1),
                    text: source,
                    kind,
                })
            })
            .collect();
        let text = assemble(&sources, &range);
        (!text.is_empty()).then_some(text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Header,
    Body,
}

pub struct PageSelect {
    pub header: Region,
    pub body: Region,
}

impl PageSelect {
    pub fn new() -> Self {
        Self {
            header: Region::new(),
            body: Region::new(),
        }
    }

    /// Forgets the texts of the last render; call before building the page.
    pub fn begin(&mut self) {
        self.header.texts.get_mut().0.clear();
        self.body.texts.get_mut().0.clear();
    }

    /// Call once the page is built: hands the selection to its texts and
    /// scrolls the body while a drag sits near its edge.
    pub fn frame(&mut self, scroll: &ScrollHandle, window: &mut Window) {
        let Self { header, body } = self;
        header.select.frame_fixed(&*header.texts.borrow());
        body.select.frame(&*body.texts.borrow(), scroll, window);
    }

    /// Reports the mouse over `child`, which holds the texts of `area`.
    /// `select` finds this in the view.
    pub fn layer<V: 'static>(
        &self,
        area: Area,
        child: impl IntoElement,
        select: fn(&mut V) -> &mut Self,
        cx: &Context<V>,
    ) -> PointerLayer {
        let view = cx.weak_entity();
        let handler: PointerHandler = Rc::new(move |event, _, cx| {
            view.update(cx, |view, cx| {
                let (consumed, changed) = select(view).pointer(area, event);
                if changed {
                    cx.notify();
                }
                consumed
            })
            .unwrap_or(false)
        });
        let region = match area {
            Area::Header => &self.header,
            Area::Body => &self.body,
        };
        PointerLayer::new(child, handler).host(region.select.host.clone())
    }

    /// Whether the event is consumed, and whether the selection changed.
    fn pointer(&mut self, area: Area, event: Pointer) -> (bool, bool) {
        let (region, other) = match area {
            Area::Header => (&mut self.header, &mut self.body),
            Area::Body => (&mut self.body, &mut self.header),
        };
        let cleared = matches!(event, Pointer::Down { .. }) && other.select.clear();
        let outcome = region.select.pointer(event, &*region.texts.borrow());
        (outcome.consumed, outcome.changed || cleared)
    }

    pub fn selected_text(&self, docs: &Docs) -> Option<String> {
        (self.header.selected_text(docs)).or_else(|| self.body.selected_text(docs))
    }

    /// Copy and Escape; `true` when the page has to be drawn again.
    pub fn key(&mut self, event: &KeyDownEvent, docs: &Docs, cx: &mut App) -> bool {
        let key = &event.keystroke;
        let action = (self.header.select.key(key)).or_else(|| self.body.select.key(key));
        match action {
            Some(KeyAction::Copy) => {
                if let Some(text) = self.selected_text(docs) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    cx.stop_propagation();
                }
                false
            }
            Some(KeyAction::Clear) => {
                self.header.select.clear();
                self.body.select.clear();
                cx.stop_propagation();
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
#[path = "tests/page_select.rs"]
mod tests;
