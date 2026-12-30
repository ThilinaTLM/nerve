//! Blocks → GPUI elements, styled like `ui-kit`'s `Markdown.svelte`.

use gpui::StyledImage as _;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Font, FontStyle, FontWeight, Hsla, InteractiveElement,
    InteractiveText, IntoElement, ParentElement, Rems, RenderImage, Role, SharedString,
    StatefulInteractiveElement, StrikethroughStyle, Styled, StyledText, TextLayout, TextRun,
    UnderlineStyle, div, prelude::FluentBuilder, px, rems,
};
use nerve_ui::components::{CodeBlock, Tooltip};
use nerve_ui::selection::{Selectable, TextKind, TextSlot};
use nerve_ui::style::{FONT_MONO_INLINE, FONT_SANS, radius};
use nerve_ui::{ActiveTheme, Icon, IconName, IconSize, StyledExt, TextRole, Tone};

use super::chips::{self, Label};
use super::decor::{self, StreamDecor, TrailingCaret};
use super::env::{DocEnv, ImageState};
use super::frames::{Chip, Frame, Framed, take_frames};
use super::highlight;
use super::links;
use super::parse::{Block, BlockKind, Code, Inline, InlineImage, Item, Link, Segment, Style};
use super::table;
use crate::mermaid::{self, MermaidCanvas};

// Spacing follows `Markdown.svelte` in rems, so it scales with the UI size.
// The web's `--spacing` is 0.25rem.

/// Margin between blocks (`spacing * 1.5`).
const BLOCK_GAP: Rems = rems(0.375);
/// Space above a heading (`spacing * 6`) and below it (`spacing * 1`).
const HEADING_ABOVE: Rems = rems(1.5);
const HEADING_BELOW: Rems = rems(0.25);
/// Headings are body-sized at `line-height: 1.25`.
const HEADING_LINE: Rems = rems(TextRole::Body.size().0 * 1.25);
/// Margin between blocks of a file's page.
const PAGE_BLOCK_GAP: Rems = rems(0.75);

/// A heading on a file's page: the web's preview sets every heading at body
/// size, which reads as a list of bold lines in a long document, so the page
/// scales them. Headings carry no rule of their own; only an explicit `---`
/// draws a line.
struct HeadingStyle {
    size: f32,
    weight: FontWeight,
    above: Rems,
    below: Rems,
}

fn heading_style(level: u8) -> HeadingStyle {
    let (size, weight, above, below) = match level {
        // Sizes are multiples of the body size (15px): a title is a third
        // larger, and level 4 and below are body-sized bold lines.
        1 => (1.35, FontWeight::SEMIBOLD, 0.25, 0.625),
        2 => (1.2, FontWeight::SEMIBOLD, 1.5, 0.5),
        3 => (1.1, FontWeight::SEMIBOLD, 1.25, 0.4),
        4 => (1., FontWeight::SEMIBOLD, 1., 0.3),
        5 => (1., FontWeight::MEDIUM, 1., 0.3),
        _ => (0.93, FontWeight::MEDIUM, 1., 0.3),
    };
    HeadingStyle {
        size,
        weight,
        above: rems(above),
        below: rems(below),
    }
}

/// Space between blocks inside a list item (`li > p` margin `0.25rem`).
const ITEM_GAP: Rems = rems(0.25);
/// Space between list items (`li` margin `0.2rem`).
const ITEM_SPACING: Rems = rems(0.2);
/// Where an item's text starts: the list's `padding-left: 1.35rem` plus the
/// item's `0.15rem`.
const ITEM_INDENT: Rems = rems(1.5);
/// A bullet (Chrome's disc, circle and square markers are about a third of
/// an em) and the space between it and the text (an em).
const BULLET: Rems = rems(TextRole::Body.size().0 * 0.385);
const BULLET_GAP: Rems = TextRole::Body.size();
/// The space after a number (`1.` plus the marker's trailing space).
const NUMBER_GAP: Rems = rems(0.375);
/// Task lists: `padding-left: 0.2rem`, a `spacing * 3.5` checkbox, and the
/// item text at `spacing * 5` past the list padding.
const TASK_INSET: Rems = rems(0.2);
const CHECKBOX: Rems = rems(0.875);
const TASK_INDENT: Rems = rems(1.25);
/// Quote text sits `0.85rem` from its rule.
const QUOTE_INDENT: Rems = rems(0.85);
/// Reasoning is a step smaller than prose (14/22px against 15/23px).
pub const THINKING_SIZE: Rems = rems(0.875);
pub const THINKING_LINE: Rems = rems(1.375);

/// Reasoning text: the muted foreground, faded further so it recedes behind
/// the answer.
pub fn thinking_ink(cx: &App) -> Hsla {
    let mut color = cx.theme().colors.text.muted;
    color.a *= 0.8;
    color
}

/// One line of the document's text.
fn text_line(walk: Walk) -> Rems {
    if walk.thinking {
        THINKING_LINE
    } else {
        TextRole::Body.line_height()
    }
}

/// What a walk down the tree carries.
#[derive(Clone, Copy)]
pub struct Walk<'a> {
    /// Distinguishes this document's element ids from others on screen.
    pub doc: usize,
    pub depth: usize,
    /// The last block is still being streamed: leave its code unhighlighted.
    pub open_last: bool,
    /// The end of a streaming document; only the blocks that end it carry it.
    pub decor: Option<&'a StreamDecor>,
    /// Reasoning text: muted italic prose.
    pub thinking: bool,
    /// Text of a table's cell.
    pub cell: bool,
    /// The selectable text this document's texts belong to; `None` when the
    /// document is not part of the selection.
    pub select: Option<&'a TextSlot>,
    /// Links and images, in a file tab.
    pub env: Option<&'a DocEnv>,
    pub cx: &'a App,
}

impl Walk<'_> {
    pub fn id(&self, kind: &'static str, at: usize) -> ElementId {
        ElementId::NamedInteger(kind.into(), ((self.doc as u64) << 40) ^ at as u64)
    }

    fn nested(self) -> Self {
        Self {
            depth: self.depth + 1,
            ..self
        }
    }
}

/// How blocks in a column are spaced.
#[derive(Clone, Copy)]
pub enum Gaps {
    /// The web's collapsing margins between top-level or quoted blocks.
    Document,
    /// Inside a list item.
    Item,
}

impl Gaps {
    fn between(self, above: &BlockKind, below: &BlockKind, page: bool) -> Rems {
        match self {
            Gaps::Document => {
                let gap = if page { PAGE_BLOCK_GAP } else { BLOCK_GAP };
                let bottom = match above {
                    BlockKind::Heading(level, _) if page => heading_style(*level).below,
                    BlockKind::Heading(..) => HEADING_BELOW,
                    _ => gap,
                };
                let top = match below {
                    BlockKind::Heading(level, _) if page => heading_style(*level).above,
                    BlockKind::Heading(..) => HEADING_ABOVE,
                    _ => gap,
                };
                if bottom.0 > top.0 { bottom } else { top }
            }
            // A nested list follows its item's text directly: on the web it
            // is the item's first element, whose top margin is zeroed.
            Gaps::Item => match (above, below) {
                (BlockKind::Paragraph(_), BlockKind::List { .. }) => rems(0.),
                _ => ITEM_GAP,
            },
        }
    }
}

/// A column of blocks.
pub fn blocks(list: &[Block], walk: Walk, gaps: Gaps) -> AnyElement {
    let refs: Vec<&Block> = list.iter().collect();
    column(&refs, walk, gaps).into_any_element()
}

/// [`blocks`] over blocks from several lists (a document's prefix and tail).
pub fn column(blocks: &[&Block], walk: Walk, gaps: Gaps) -> gpui::Div {
    let last = blocks.len().saturating_sub(1);
    div()
        .v_flex()
        .w_full()
        .min_w_0()
        .children(blocks.iter().enumerate().map(|(ix, b)| {
            let above = ix.checked_sub(1).map(|i| &blocks[i].kind);
            let b = *b;
            div()
                .when_some(above, |el, above| {
                    el.mt(gaps.between(above, &b.kind, walk.env.is_some_and(|e| e.page)))
                })
                .child(block(
                    b,
                    Walk {
                        open_last: walk.open_last && ix == last,
                        decor: walk.decor.filter(|_| ix == last),
                        ..walk
                    },
                ))
        }))
}

fn block(b: &Block, walk: Walk) -> AnyElement {
    let c = &walk.cx.theme().colors;
    let at = b.range.start;
    match &b.kind {
        BlockKind::Paragraph(inline) if walk.env.is_some() && image_only(inline) => {
            image_row(inline, at, walk)
        }
        BlockKind::Paragraph(inline) => {
            let (inline, base) = prose(inline, walk);
            div()
                .child(self::inline(&inline, walk, walk.id("md-p", at), &base))
                .into_any_element()
        }
        BlockKind::Heading(level, inline) if walk.env.is_some_and(|e| e.page) => {
            let style = heading_style(*level);
            let size = TextRole::Body.size().0 * style.size;
            div()
                .text_size(rems(size))
                .line_height(rems(size * 1.25))
                .child(self::inline(
                    inline,
                    walk,
                    walk.id("md-h", at),
                    &InlineBase {
                        color: if *level >= 6 {
                            c.text.muted
                        } else {
                            c.text.default
                        },
                        weight: style.weight,
                        italic: false,
                    },
                ))
                .into_any_element()
        }
        BlockKind::Heading(_, inline) => div()
            .line_height(HEADING_LINE)
            .child(self::inline(
                inline,
                walk,
                walk.id("md-h", at),
                &InlineBase {
                    color: if walk.thinking {
                        thinking_ink(walk.cx)
                    } else {
                        c.text.default
                    },
                    weight: FontWeight::MEDIUM,
                    italic: false,
                },
            ))
            .into_any_element(),
        BlockKind::Code(code) => code_block(code, at, walk),
        BlockKind::List { start, items } => list(*start, items, at, walk),
        BlockKind::Quote(children) => div()
            .border_l_2()
            .border_color(c.text.accent)
            .pl(QUOTE_INDENT)
            .text_color(c.text.muted)
            .child(blocks(children, walk, Gaps::Document))
            .into_any_element(),
        BlockKind::Table(t) => table::render(
            t,
            at,
            Walk {
                decor: None,
                ..walk
            },
        ),
        BlockKind::Rule => div()
            .h(px(1.))
            .w_full()
            .bg(c.border.default)
            .into_any_element(),
    }
}

/// A paragraph of only images (and the links around them): shown as
/// pictures when the host loads them.
fn image_only(inline: &Inline) -> bool {
    if inline.images.is_empty() {
        return false;
    }
    let mut at = 0;
    for image in &inline.images {
        if !inline.text[at..image.range.start].trim().is_empty() {
            return false;
        }
        at = image.range.end;
    }
    inline.text[at..].trim().is_empty()
}

/// Collects the addresses of the pictures `block` holds.
pub fn collect_images(block: &Block, out: &mut Vec<String>) {
    match &block.kind {
        BlockKind::Paragraph(inline) if image_only(inline) => {
            // Both variants, so a change of theme shows the other at once.
            let sources = inline.images.iter();
            for src in sources.flat_map(|i| std::iter::once(&i.src).chain(&i.dark)) {
                if !out.contains(src) {
                    out.push(src.clone());
                }
            }
        }
        BlockKind::Quote(blocks) => blocks.iter().for_each(|b| collect_images(b, out)),
        BlockKind::List { items, .. } => items
            .iter()
            .flat_map(|item| &item.blocks)
            .for_each(|b| collect_images(b, out)),
        _ => {}
    }
}

/// A row of pictures at their own size, shrunk to the column. A picture
/// inside a link opens it.
fn image_row(inline: &Inline, at: usize, walk: Walk) -> AnyElement {
    let Some(env) = walk.env else {
        return div().into_any_element();
    };
    let c = &walk.cx.theme().colors;
    let dark = walk.cx.theme().id.is_dark();
    div()
        .h_flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .children(inline.images.iter().map(|image| {
            // The text is no longer than its source, so this is unique.
            let id = |kind| walk.id(kind, at + image.range.start);
            let link = inline
                .links
                .iter()
                .find(|l| l.range.start <= image.range.start && image.range.end <= l.range.end);
            let ImageState::Ready {
                image: shown,
                width,
                height,
            } = (env.image)(image.address(dark), walk.cx)
            else {
                return image_chip(inline, image, link, id("md-image"), walk);
            };
            let picture = picture(shown, shown_size((width, height), image.size));
            match link {
                Some(link) => {
                    let (href, open) = (link.href.clone(), env.open_link.clone());
                    div()
                        .id(id("md-image-link"))
                        .max_w_full()
                        .cursor_pointer()
                        .on_click(move |_, _, cx| open(&href, cx))
                        .child(picture)
                        .into_any_element()
                }
                None => picture,
            }
        }))
        .text_color(c.text.muted)
        .into_any_element()
}

/// The size to show a picture of `own` size in when it asks for `wanted`; one
/// side alone keeps the proportions.
fn shown_size(own: (u32, u32), wanted: (Option<u32>, Option<u32>)) -> (f32, f32) {
    let (width, height) = (own.0.max(1) as f32, own.1.max(1) as f32);
    match (wanted.0.map(|w| w as f32), wanted.1.map(|h| h as f32)) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * height / width),
        (None, Some(h)) => (h * width / height, h),
        (None, None) => (width, height),
    }
}

fn picture(image: Arc<RenderImage>, (width, height): (f32, f32)) -> AnyElement {
    div()
        .w(px(width))
        .max_w_full()
        .aspect_ratio(width / height.max(1.))
        .child(
            gpui::img(gpui::ImageSource::Render(image))
                .size_full()
                .object_fit(gpui::ObjectFit::Contain),
        )
        .into_any_element()
}

/// The chip of a picture that is loading or cannot be shown.
fn image_chip(
    inline: &Inline,
    image: &InlineImage,
    link: Option<&Link>,
    id: ElementId,
    walk: Walk,
) -> AnyElement {
    let text = inline.text[image.range.clone()].to_string();
    let range = 0..text.len();
    let alone = Inline {
        segments: vec![Segment {
            len: text.len(),
            style: Style::IMAGE,
        }],
        links: link
            .map(|l| Link {
                range: range.clone(),
                ..l.clone()
            })
            .into_iter()
            .collect(),
        images: vec![InlineImage {
            range,
            ..image.clone()
        }],
        text,
        ..Inline::default()
    };
    self::inline(
        &alone,
        Walk {
            select: None,
            decor: None,
            ..walk
        },
        id,
        &InlineBase::body(walk.cx),
    )
}

/// A Mermaid block's frame on the page (the web's `mermaid-block h-80`).
const DIAGRAM_HEIGHT: Rems = rems(20.);

fn code_block(code: &Code, at: usize, walk: Walk) -> AnyElement {
    // A diagram still being streamed shows as code until its fence closes.
    let is_diagram = code.lang.as_deref().is_some_and(mermaid::is_mermaid);
    if is_diagram && !walk.open_last {
        let c = &walk.cx.theme().colors;
        return div()
            .w_full()
            .h(DIAGRAM_HEIGHT)
            .rounded(radius::SM)
            .border_1()
            .border_color(c.border.default)
            .overflow_hidden()
            .child(MermaidCanvas::new(
                walk.id("md-mermaid", at),
                code.text.clone(),
            ))
            .into_any_element();
    }
    let spans = match (&code.lang, walk.open_last) {
        (Some(lang), false) => highlight::highlighted(&code.text, lang, walk.cx),
        _ => None,
    };
    let label = code.lang.as_deref().map(|lang| {
        if mermaid::is_mermaid(lang) {
            "Diagram".to_string()
        } else {
            lang.to_string()
        }
    });
    CodeBlock::new(walk.id("md-code", at), code.text.clone())
        .language(label.map(Into::into))
        .highlights(spans)
        .selectable(walk.select.cloned(), code.map.clone())
        .into_any_element()
}

fn list(start: Option<u64>, items: &[Item], at: usize, walk: Walk) -> AnyElement {
    let c = &walk.cx.theme().colors;
    let ink = if walk.thinking {
        thinking_ink(walk.cx)
    } else {
        InlineBase::body(walk.cx).color
    };
    let inner = walk.nested();
    let task_list = items.iter().any(|item| item.checked.is_some());
    // The lead column is one body line tall, so a marker centres on the
    // item's first line.
    let line = text_line(walk);
    div()
        .v_flex()
        .w_full()
        .min_w_0()
        .when(task_list, |el| el.pl(TASK_INSET))
        .children(items.iter().enumerate().map(|(ix, item)| {
            let content = div().flex_1().min_w_0().child(blocks(
                &item.blocks,
                inner_walk(inner, walk, ix == items.len() - 1),
                Gaps::Item,
            ));
            let lead = if task_list {
                let checked = item.checked == Some(true);
                // Read-only, like the web's disabled checkboxes: muted, not
                // the accent a control would use.
                div().flex_none().w(TASK_INDENT).h(line).h_flex().child(
                    div()
                        .size(CHECKBOX)
                        .rounded(radius::SM)
                        .border_1()
                        .border_color(if checked {
                            c.text.disabled
                        } else {
                            c.border.input
                        })
                        .bg(if checked {
                            c.text.disabled
                        } else {
                            c.element.background
                        })
                        .h_flex()
                        .justify_center()
                        .when(checked, |el| {
                            el.child(
                                Icon::new(IconName::Check)
                                    .size(IconSize::XSmall)
                                    .color(c.surface.editor),
                            )
                        }),
                )
            } else {
                let lead = div()
                    .flex_none()
                    .w(ITEM_INDENT)
                    .h(line)
                    .h_flex()
                    .justify_end();
                match start {
                    None => lead.pr(BULLET_GAP).child(bullet(walk.depth, ink)),
                    Some(first) => lead
                        .pr(NUMBER_GAP)
                        .text_color(ink)
                        .child(number(first + ix as u64, walk.depth)),
                }
            };
            div()
                .id(walk.id("md-li", at + ix))
                .when(ix > 0, |el| el.mt(ITEM_SPACING))
                .h_flex()
                .items_start()
                .child(lead)
                .child(content)
        }))
        .into_any_element()
}

/// Chrome's `disc`, `circle` and `square` markers by nesting depth, drawn
/// rather than typed: Outfit has only the disc glyph.
fn bullet(depth: usize, color: Hsla) -> impl IntoElement {
    let dot = div().flex_none().size(BULLET);
    match depth % 3 {
        0 => dot.rounded_full().bg(color),
        1 => dot.rounded_full().border_1().border_color(color),
        _ => dot.size(rems(BULLET.0 * 0.9)).bg(color),
    }
}

/// The still-open block can only be inside the last item.
fn inner_walk<'a>(inner: Walk<'a>, outer: Walk<'a>, last: bool) -> Walk<'a> {
    Walk {
        open_last: outer.open_last && last,
        decor: outer.decor.filter(|_| last),
        ..inner
    }
}

/// An ordered list's number: decimal, then `lower-alpha`, then
/// `lower-roman`, by nesting depth.
fn number(n: u64, depth: usize) -> String {
    match depth % 3 {
        0 => format!("{n}."),
        1 => format!("{}.", alpha(n)),
        _ => format!("{}.", roman(n)),
    }
}

/// 1 → a, 26 → z, 27 → aa.
fn alpha(mut n: u64) -> String {
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push((b'a' + (n % 26) as u8) as char);
        n /= 26;
    }
    out.iter().rev().collect()
}

fn roman(mut n: u64) -> String {
    const NUMERALS: [(u64, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    for (value, text) in NUMERALS {
        while n >= value {
            out.push_str(text);
            n -= value;
        }
    }
    out
}

/// The colour and weight text starts from before its spans apply.
pub struct InlineBase {
    pub color: Hsla,
    pub weight: FontWeight,
    /// Everything but code is italic (reasoning).
    pub italic: bool,
}

impl InlineBase {
    /// Prose: the foreground at 92%, as `.markdown` sets it.
    pub fn body(cx: &App) -> Self {
        let mut color = cx.theme().colors.text.default;
        color.a *= 0.92;
        Self {
            color,
            weight: FontWeight::NORMAL,
            italic: false,
        }
    }
}

/// A paragraph's text and base. Reasoning is muted and italic, and a
/// paragraph that is only bold text (`**Step**`) is a quiet step heading:
/// muted, upright and regular.
fn prose<'a>(inline: &'a Inline, walk: Walk) -> (Cow<'a, Inline>, InlineBase) {
    if !walk.thinking {
        return (Cow::Borrowed(inline), InlineBase::body(walk.cx));
    }
    let muted = thinking_ink(walk.cx);
    let mut at = 0;
    let mut any_bold = false;
    let bold_only = inline.segments.iter().all(|s| {
        let text = &inline.text[at..at + s.len];
        at += s.len;
        any_bold |= s.style.has(Style::STRONG);
        s.style.has(Style::STRONG) || text.trim().is_empty()
    }) && any_bold;
    let base = InlineBase {
        color: muted,
        weight: FontWeight::NORMAL,
        italic: !bold_only,
    };
    if !bold_only {
        return (Cow::Borrowed(inline), base);
    }
    let mut plain = inline.clone();
    for segment in &mut plain.segments {
        segment.style = segment.style.without(Style::STRONG);
    }
    (Cow::Owned(plain), base)
}

/// The text runs for `inline`.
///
/// Takes the [`framed`] form of the inline (as [`inline`] renders it).
pub fn runs(inline: &Inline, base: &InlineBase, cx: &App) -> Vec<TextRun> {
    let c = &cx.theme().colors;
    let mut at = 0;
    inline
        .segments
        .iter()
        .filter(|s| s.len > 0)
        .map(|s| {
            let style = s.style;
            let pad = inline.text[at..at + s.len] == *PAD_STR;
            at += s.len;
            let mut color = base.color;
            let mut weight = base.weight;
            let mut background = None;
            let mut underline = None;
            if style.has(Style::STRONG) {
                weight = if base.weight.0 > FontWeight::MEDIUM.0 {
                    base.weight
                } else {
                    FontWeight::MEDIUM
                };
            }
            if style.has(Style::CODE) && !style.has(Style::IMAGE) {
                let mut tint = base.color;
                tint.a = 0.14;
                background = Some(tint);
            }
            if style.has(Style::LINK) {
                color = c.text.accent;
                let mut line = c.text.accent;
                line.a *= 0.5;
                underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(line),
                    wavy: false,
                });
            }
            if style.has(Style::IMAGE) {
                // The chip is drawn by its frame.
                color = base.color;
                underline = None;
            }
            TextRun {
                len: s.len,
                font: Font {
                    family: if style.has(Style::CODE) && !pad {
                        FONT_MONO_INLINE.into()
                    } else {
                        FONT_SANS.into()
                    },
                    weight,
                    style: if style.has(Style::EMPHASIS) || (base.italic && !style.has(Style::CODE))
                    {
                        FontStyle::Italic
                    } else {
                        FontStyle::Normal
                    },
                    ..Font::default()
                },
                color,
                background_color: background,
                underline,
                strikethrough: style.has(Style::STRIKE).then(|| StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(color),
                }),
            }
        })
        .collect()
}

/// Styled text; links are clickable.
pub fn inline(inline: &Inline, walk: Walk, id: ElementId, base: &InlineBase) -> AnyElement {
    if inline.text.is_empty() {
        return div().into_any_element();
    }
    let source = inline;
    let (inline, labels) = framed(source, walk.cell, walk.cx);
    let inline = &*inline;
    let mut runs = runs(inline, base, walk.cx);
    let fades = walk
        .decor
        .map(|decor| decor.text_fades(&inline.text))
        .unwrap_or_default();
    runs = decor::fade_runs(runs, &fades);
    let mut frames = take_frames(&mut runs);
    let c = &walk.cx.theme().colors;
    // See-through, so the selection painted behind the text shows.
    let mut tint = c.text.default;
    tint.a = 0.07;
    frames.extend(inline.images.iter().zip(&labels).map(|(image, label)| {
        let alpha = fades
            .iter()
            .find(|(range, _)| range.contains(&image.range.start))
            .map_or(1., |(_, alpha)| *alpha);
        let faded = |color: Hsla| color.opacity(alpha);
        Frame {
            range: image.range.clone(),
            color: faded(tint),
            chip: Some(Chip {
                border: faded(c.border.default),
                icon: faded(walk.cx.theme().status(Tone::Info).fg),
                label: label.clone(),
                text: faded(base.color),
            }),
        }
    }));
    let titles = image_titles(source, inline, &labels, walk.cx.theme().id.is_dark());
    let text = StyledText::new(SharedString::from(inline.text.clone())).with_runs(runs);
    let layout = text.layout().clone();
    let open = walk.env.map(|env| env.open_link.clone());
    let element = linked(inline, &source.text, titles, text, id, layout.clone(), open);
    let element = if frames.is_empty() {
        element
    } else {
        Framed {
            child: element,
            layout: layout.clone(),
            frames,
        }
        .into_any_element()
    };
    let element = match walk.decor {
        Some(decor) if decor.caret => TrailingCaret {
            child: element,
            layout: layout.clone(),
            caret: decor::caret(),
        }
        .into_any_element(),
        _ => element,
    };
    match walk.select {
        Some(slot) => Selectable::new(
            element,
            layout,
            slot.clone(),
            TextKind::Prose,
            inline.text.clone(),
            inline.map.clone(),
        )
        .into_any_element(),
        None => element,
    }
}

/// What hovering the chips of `shown` says: the whole alt text if the label is
/// cut, and the image's address unless the image is in the text itself.
fn image_titles(
    source: &Inline,
    shown: &Inline,
    labels: &[Label],
    dark: bool,
) -> Vec<(Range<usize>, SharedString)> {
    source
        .images
        .iter()
        .zip(&shown.images)
        .zip(labels)
        .filter_map(|((image, shown), label)| {
            let alt = label.cut.then(|| &source.text[image.range.clone()]);
            let src = Some(image.address(dark)).filter(|src| links::can_open_image(src));
            let lines: Vec<&str> = alt.into_iter().chain(src).collect();
            (!lines.is_empty()).then(|| (shown.range.clone(), lines.join("\n").into()))
        })
        .collect()
}

/// `text`, with its links clickable and `titles` shown over their ranges on
/// hover. `plain` is the text for screen readers, which cannot read the chips.
fn linked(
    inline: &Inline,
    plain: &str,
    titles: Vec<(Range<usize>, SharedString)>,
    text: StyledText,
    id: ElementId,
    layout: TextLayout,
    open: Option<super::env::LinkHandler>,
) -> AnyElement {
    if inline.links.is_empty() && titles.is_empty() {
        return text.into_any_element();
    }
    let ranges: Vec<_> = inline.links.iter().map(|l| l.range.clone()).collect();
    let links: Vec<Link> = inline.links.clone();
    // `InteractiveText` only shows the pointing hand over links here. Its own
    // click needs a frame between press and release, so a touchpad tap
    // (press and release together) would be lost; the wrapper's click is not.
    div()
        .id(id.clone())
        .when(!inline.images.is_empty(), |el| {
            el.role(Role::Group).aria_label(plain.to_string())
        })
        .child(
            InteractiveText::new(id, text)
                .on_click(ranges, |_, _, _| {})
                .when(!titles.is_empty(), |text| {
                    text.tooltip(move |at, window, cx| {
                        let (_, title) = titles.iter().find(|(range, _)| range.contains(&at))?;
                        Some(Tooltip::text(title.clone())(window, cx))
                    })
                }),
        )
        .on_click(move |event, _, cx| {
            let ClickEvent::Mouse(click) = event else {
                return;
            };
            let (Ok(down), Ok(up)) = (
                layout.index_for_position(click.down.position),
                layout.index_for_position(click.up.position),
            ) else {
                return;
            };
            if let Some(link) = links
                .iter()
                .find(|l| l.range.contains(&down) && l.range.contains(&up))
            {
                match &open {
                    Some(open) => open(&link.href, cx),
                    None if link.image => links::open_image(&link.href, cx),
                    None => links::open(&link.href, cx),
                }
            }
        })
        .into_any_element()
}

/// Pads each end of an inline code span inside its background, like the web's
/// `padding: 0 0.3rem`. Text runs cannot pad, so the padding is a no-break
/// space in the sans font (about 0.2em).
pub const PAD: char = '\u{a0}';
const PAD_STR: &str = "\u{a0}";

/// `inline` as it is laid out, and the labels of its images: a [`PAD`] around
/// each code span, and the text of each image replaced by the spaces that keep
/// room for its chip. The ranges of links and images move with the text; a
/// link includes the padding of a span it starts or ends with. An image outside
/// a link becomes a link to itself.
pub fn framed<'a>(inline: &'a Inline, cell: bool, cx: &App) -> (Cow<'a, Inline>, Vec<Label>) {
    let labels: Vec<Label> = inline
        .images
        .iter()
        .map(|image| chips::label(&inline.text[image.range.clone()], cell, cx))
        .collect();
    let spaces: Vec<usize> = labels.iter().map(|l| l.spaces).collect();
    let dark = cx.theme().id.is_dark();
    (padded(inline, &spaces, dark), labels)
}

/// [`framed`], with the `chips` as wide as so many spaces, for a `dark` theme.
fn padded<'a>(inline: &'a Inline, chips: &[usize], dark: bool) -> Cow<'a, Inline> {
    let pad = PAD.len_utf8();
    let chips: Vec<(&Range<usize>, usize)> = inline
        .images
        .iter()
        .zip(chips)
        .map(|(image, spaces)| {
            let source = inline.map.source_len(&image.range);
            // As long as its source, it would count as a copy of it.
            let same = spaces * pad == source;
            (&image.range, spaces + usize::from(same))
        })
        .collect();
    let in_chip = |at: usize| chips.iter().any(|(range, _)| range.contains(&at));

    let mut text = String::with_capacity(inline.text.len() + 16);
    let mut segments = Vec::with_capacity(inline.segments.len() + 4);
    let mut code: Vec<Range<usize>> = Vec::new();
    let mut at = 0;
    for s in inline.segments.iter().filter(|s| s.len > 0) {
        let range = at..at + s.len;
        at = range.end;
        if let Some((_, spaces)) = chips.iter().find(|(chip, _)| chip.start == range.start) {
            push_pads(&mut text, &mut segments, *spaces, Style::IMAGE);
        }
        if in_chip(range.start) {
            continue;
        }
        let framed = s.style.has(Style::CODE);
        push_pads(&mut text, &mut segments, usize::from(framed), s.style);
        text.push_str(&inline.text[range.clone()]);
        segments.push(*s);
        push_pads(&mut text, &mut segments, usize::from(framed), s.style);
        if framed {
            code.push(range);
        }
    }
    if code.is_empty() && chips.is_empty() {
        return Cow::Borrowed(inline);
    }

    // Later changes first, so earlier offsets keep their place.
    let mut changes: Vec<(Range<usize>, usize)> = code
        .iter()
        .flat_map(|c| [(c.start..c.start, 1), (c.end..c.end, 1)])
        .chain(chips.iter().map(|(range, n)| ((*range).clone(), *n)))
        .collect();
    changes.sort_by_key(|(range, _)| std::cmp::Reverse((range.start, range.end)));
    let map = changes
        .into_iter()
        .fold(inline.map.clone(), |map, (range, spaces)| {
            if range.is_empty() {
                map.insert(range.start, spaces * pad)
            } else {
                map.replace(range, spaces * pad)
            }
        });
    let shift = |o: usize| {
        let pads = code.iter().filter(|c| c.start < o).count()
            + code.iter().filter(|c| c.end <= o).count();
        chips
            .iter()
            .filter(|(range, _)| range.end <= o)
            .fold(o + pads * pad, |o, (range, spaces)| {
                o + spaces * pad - range.len()
            })
    };
    let shifted = |range: &Range<usize>| shift(range.start)..shift(range.end);
    let mut links: Vec<Link> = inline
        .links
        .iter()
        // A link in an image's text went with it.
        .filter(|l| {
            !chips.iter().any(|(chip, _)| {
                chip.start <= l.range.start && l.range.end <= chip.end && **chip != l.range
            })
        })
        .map(|l| Link {
            range: shifted(&l.range),
            ..l.clone()
        })
        .collect();
    let images: Vec<InlineImage> = inline
        .images
        .iter()
        .map(|i| InlineImage {
            range: shifted(&i.range),
            ..i.clone()
        })
        .collect();
    for image in &images {
        let in_link = links
            .iter()
            .any(|l| l.range.start <= image.range.start && image.range.end <= l.range.end);
        if !in_link && links::can_open_image(image.address(dark)) {
            links.push(Link {
                range: image.range.clone(),
                href: image.address(dark).to_string(),
                image: true,
            });
        }
    }
    Cow::Owned(Inline {
        text,
        segments,
        links,
        images,
        map,
    })
}

/// Appends padding, each space as a segment: [`runs`] knows it by its text.
fn push_pads(text: &mut String, segments: &mut Vec<Segment>, spaces: usize, style: Style) {
    for _ in 0..spaces {
        text.push(PAD);
        segments.push(Segment {
            len: PAD.len_utf8(),
            style,
        });
    }
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;
