//! Markdown for the transcript: GFM parsing into a block tree, the web's
//! stable-prefix/tail streaming split, tree-sitter highlighting and GPUI
//! rendering.
//!
//! A [`MarkdownDoc`] keeps the blocks of the stable prefix (cut at the last
//! blank line outside a fence) and of the live tail. Appending re-parses only
//! from the split; any other change re-parses everything.

mod chips;
mod column_widths;
mod decor;
mod env;
mod frames;
pub mod highlight;
mod html;
pub mod links;
pub mod parse;
mod render;
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
pub mod sample;
mod select;
mod stream;
mod table;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{
    AnyElement, App, Bounds, IntoElement, ParentElement, Pixels, Styled, div,
    prelude::FluentBuilder,
};
use nerve_ui::{ActiveTheme, StyledExt, TextRole};

pub use decor::StreamDecor;
pub use env::{DocEnv, ImageState};
pub use parse::Block;
use render::Walk;

/// Where the last frame put each top-level block, in window coordinates.
pub type BlockBounds = Rc<RefCell<Vec<Bounds<Pixels>>>>;

/// How a document renders beyond its content.
#[derive(Clone, Debug, Default)]
pub struct RenderOptions {
    /// A streaming document's end: `fades` (source ranges, from `ChunkFade`)
    /// fade in and, with `caret`, the caret follows the last character, or
    /// sits on its own line when the document ends in code, a table or a
    /// rule.
    pub stream: Option<StreamDecor>,
    /// Reasoning: muted italic prose, and bold-only paragraphs as quiet step
    /// headings (`ThinkingGroup.svelte`).
    pub thinking: bool,
    /// Makes the document's texts selectable as this slot of the row being
    /// built (`nerve_ui::selection`); `None` leaves them out of the
    /// selection (cards, dialogs).
    pub slot: Option<u32>,
    /// Filled with the bounds of the top-level blocks.
    pub blocks: Option<BlockBounds>,
}

/// A parsed Markdown message.
pub struct MarkdownDoc {
    /// Keeps this document's element ids (link and scroll state) apart.
    id: usize,
    source: String,
    streaming: bool,
    /// Byte offset where the live tail starts; the prefix before it is stable.
    split: usize,
    prefix: Vec<Block>,
    tail: Vec<Block>,
    /// Bytes the last `new`/`update` handed to the parser.
    #[cfg(test)]
    parsed_bytes: usize,
}

impl MarkdownDoc {
    pub fn new(source: &str, streaming: bool) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(1);
        let mut doc = Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            source: String::new(),
            streaming,
            split: 0,
            prefix: Vec::new(),
            tail: Vec::new(),
            #[cfg(test)]
            parsed_bytes: 0,
        };
        doc.reparse(source, streaming);
        doc
    }

    /// Sets the source; returns whether anything changed. Appending to a
    /// streaming source parses only from the split.
    pub fn update(&mut self, source: &str, streaming: bool) -> bool {
        if source == self.source && streaming == self.streaming {
            return false;
        }
        if streaming && self.streaming && source.starts_with(&self.source) {
            self.append(source);
        } else {
            self.reparse(source, streaming);
        }
        true
    }

    fn reparse(&mut self, source: &str, streaming: bool) {
        self.source = source.to_string();
        self.streaming = streaming;
        self.split = if streaming { stream::split(source) } else { 0 };
        self.prefix = parse::parse(&source[..self.split], 0);
        self.tail = parse::parse(&source[self.split..], self.split);
        #[cfg(test)]
        {
            self.parsed_bytes = source.len();
        }
    }

    fn append(&mut self, source: &str) {
        // The old split is a line start outside any fence, so scanning can
        // resume there.
        let boundary = stream::boundaries_from(source, self.split).last().copied();
        #[cfg(test)]
        let mut parsed = 0;
        if let Some(boundary) = boundary.filter(|b| *b > self.split) {
            // The text between the old and the new split became stable.
            self.prefix
                .extend(parse::parse(&source[self.split..boundary], self.split));
            #[cfg(test)]
            {
                parsed += boundary - self.split;
            }
            self.split = boundary;
        }
        self.tail = parse::parse(&source[self.split..], self.split);
        #[cfg(test)]
        {
            parsed += source.len() - self.split;
        }
        self.source.clear();
        self.source.push_str(source);
        #[cfg(test)]
        {
            self.parsed_bytes = parsed;
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Blocks of the stable prefix, then of the tail.
    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.prefix.iter().chain(&self.tail)
    }

    /// How many source bytes the last `new` or `update` parsed (the tail, for
    /// an append).
    #[cfg(test)]
    pub fn parsed_bytes(&self) -> usize {
        self.parsed_bytes
    }

    /// The addresses of the images that show as pictures (paragraphs of only
    /// images), once each, in document order.
    pub fn image_sources(&self) -> Vec<String> {
        let mut out = Vec::new();
        for block in self.blocks() {
            render::collect_images(block, &mut out);
        }
        out
    }

    /// What copying the source range `range` gives: the Markdown of the blocks
    /// it covers entirely, the plain text of the others.
    pub fn selected_text(&self, range: std::ops::Range<usize>) -> String {
        let blocks: Vec<&Block> = self.blocks().collect();
        select::selected(&self.source, &blocks, &range)
    }

    pub fn render(&self, cx: &App) -> AnyElement {
        self.render_with(RenderOptions::default(), cx)
    }

    pub fn render_with(&self, options: RenderOptions, cx: &App) -> AnyElement {
        self.render_in(options, None, cx)
    }

    /// [`render_with`](Self::render_with) in a file tab: `env` opens links
    /// and supplies images.
    pub fn render_in(&self, options: RenderOptions, env: Option<&DocEnv>, cx: &App) -> AnyElement {
        let c = &cx.theme().colors;
        let decor = options.stream.map(|mut decor| {
            decor.source_end = self.source.trim_end().len();
            decor
        });
        let decor = decor.as_ref();
        let slot = options
            .slot
            .and_then(|slot| nerve_ui::selection::TextSlot::current(cx, slot));
        let walk = Walk {
            doc: self.id,
            depth: 0,
            // Only the tail's last block can still be open.
            open_last: self.streaming && !self.tail.is_empty(),
            decor,
            thinking: options.thinking,
            cell: false,
            select: slot.as_ref(),
            env,
            cx,
        };
        let all: Vec<&Block> = self.blocks().collect();
        let caret_below = decor.is_some_and(|d| d.caret) && decor::last_text_block(&all).is_none();
        div()
            .v_flex()
            .w_full()
            .min_w_0()
            .map(|el| {
                if options.thinking {
                    el.text_size(render::THINKING_SIZE)
                        .line_height(render::THINKING_LINE)
                        .text_color(render::thinking_ink(cx))
                } else {
                    el.text_role(TextRole::Body).text_color(c.text.default)
                }
            })
            .when(!all.is_empty(), |el| {
                let column = render::column(&all, walk, render::Gaps::Document);
                el.child(match options.blocks {
                    Some(blocks) => column.on_children_prepainted(move |bounds, _, _| {
                        *blocks.borrow_mut() = bounds;
                    }),
                    None => column,
                })
            })
            .when(caret_below, |el| {
                el.child(
                    div()
                        .h(if options.thinking {
                            render::THINKING_LINE
                        } else {
                            TextRole::Body.line_height()
                        })
                        .flex()
                        .items_center()
                        .child(decor::caret()),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
