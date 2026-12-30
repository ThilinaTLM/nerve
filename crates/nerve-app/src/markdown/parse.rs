//! Markdown source → a block tree (GFM). Every block keeps its byte range in
//! the source, and so does every text: [`Inline`] and [`Code`] carry a
//! [`SourceMap`] from rendered bytes to source bytes, which selection and copy
//! use.

use std::ops::Range;

use nerve_ui::selection::{SourceMap, SourceMapBuilder};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::html::{self, Img};
use super::table::TableLayout;

/// What a run of inline text looks like. A set of flags, because spans nest
/// (a link inside strong text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style(u8);

impl Style {
    pub const STRONG: Style = Style(1);
    pub const EMPHASIS: Style = Style(1 << 1);
    pub const STRIKE: Style = Style(1 << 2);
    pub const CODE: Style = Style(1 << 3);
    pub const LINK: Style = Style(1 << 4);
    /// Alt text of an image, shown as a chip.
    pub const IMAGE: Style = Style(1 << 5);

    pub fn has(self, other: Style) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn without(self, other: Style) -> Style {
        Style(self.0 & !other.0)
    }
}

impl std::ops::BitOr for Style {
    type Output = Style;
    fn bitor(self, other: Style) -> Style {
        Style(self.0 | other.0)
    }
}

/// A stretch of text with one style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub len: usize,
    pub style: Style,
}

/// An image in the text: where its alt text sits in [`Inline::text`] and the
/// address it was written with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImage {
    pub range: Range<usize>,
    pub src: String,
    /// The address for a dark theme, from a `<picture>`.
    pub dark: Option<String>,
    /// The width and height an `<img>` asks for, in pixels.
    pub size: (Option<u32>, Option<u32>),
    /// It was written with alt text; otherwise the text says "image".
    pub has_alt: bool,
}

impl InlineImage {
    /// The address of the variant for the theme.
    pub fn address(&self, dark: bool) -> &str {
        match &self.dark {
            Some(src) if dark => src,
            _ => &self.src,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Byte range in [`Inline::text`].
    pub range: Range<usize>,
    pub href: String,
    /// The address of an image, on the chip that stands for it.
    pub image: bool,
}

/// Styled inline text: the text, its styled segments (covering all of it), the
/// links, and where each byte of the text came from in the document's source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub segments: Vec<Segment>,
    pub links: Vec<Link>,
    pub images: Vec<InlineImage>,
    pub map: SourceMap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub aligns: Vec<Align>,
    pub header: Vec<Inline>,
    pub rows: Vec<Vec<Inline>>,
    pub layout: TableLayout,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// `Some` for a task list item.
    pub checked: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    /// First word of the fence's info string, as written.
    pub lang: Option<String>,
    pub text: String,
    /// Where each byte of `text` came from in the document's source.
    pub map: SourceMap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph(Inline),
    Heading(u8, Inline),
    Code(Code),
    List {
        /// First number of an ordered list.
        start: Option<u64>,
        items: Vec<Item>,
    },
    Quote(Vec<Block>),
    Table(Table),
    Rule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Byte range in the document's source.
    pub range: Range<usize>,
    pub kind: BlockKind,
}

fn options() -> Options {
    Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS
}

/// Parses `source`, which starts at byte `base` of the document.
pub fn parse(source: &str, base: usize) -> Vec<Block> {
    let mut b = Builder::new(base);
    for (event, range) in Parser::new_ext(source, options()).into_offset_iter() {
        // A code span's backtick fences are not in the event.
        let fence = match event {
            Event::Code(_) => source[range.clone()]
                .bytes()
                .take_while(|b| *b == b'`')
                .count(),
            _ => 0,
        };
        b.event(event, range, fence);
    }
    b.finish()
}

enum Frame {
    Root(Vec<Block>),
    Quote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Item(Item),
}

#[derive(Clone, Copy)]
enum Pending {
    Paragraph,
    Heading(u8),
    Cell,
}

enum Open {
    Style(Style, usize),
    Link(String, usize),
    Image(usize, String),
}

#[derive(Default)]
struct InlineBuilder {
    text: String,
    spans: Vec<(Range<usize>, Style)>,
    links: Vec<Link>,
    images: Vec<InlineImage>,
    open: Vec<Open>,
    map: SourceMapBuilder,
}

impl InlineBuilder {
    /// Appends `text`, which came from `source` (document offsets).
    fn push_text(&mut self, text: &str, source: Range<usize>) {
        self.text.push_str(text);
        self.map.push(text.len(), source);
    }

    /// Appends an image of raw HTML, whose tag is at `source`.
    fn push_html_image(&mut self, img: Img, source: Range<usize>) {
        // In the alt text of a Markdown image.
        if self.open.iter().any(|o| matches!(o, Open::Image(..))) {
            return;
        }
        let has_alt = !img.alt.is_empty();
        let start = self.text.len();
        self.push_text(if has_alt { &img.alt } else { "image" }, source);
        let range = start..self.text.len();
        self.spans.push((range.clone(), Style::IMAGE));
        let in_link = self.open.iter().any(|o| matches!(o, Open::Link(..)));
        if let Some(href) = img.href.filter(|_| !in_link) {
            self.links.push(Link {
                range: range.clone(),
                href,
                image: false,
            });
        }
        self.images.push(InlineImage {
            range,
            src: img.src,
            dark: img.dark,
            size: img.size,
            has_alt,
        });
    }

    fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn finish(mut self) -> Inline {
        // Close anything left open (a truncated stream).
        while let Some(open) = self.open.pop() {
            self.close(open);
        }
        let mut cuts = vec![0, self.text.len()];
        for (range, _) in &self.spans {
            cuts.push(range.start);
            cuts.push(range.end);
        }
        cuts.sort_unstable();
        cuts.dedup();
        let segments = cuts
            .windows(2)
            .map(|w| {
                let style = self
                    .spans
                    .iter()
                    .filter(|(r, _)| r.start <= w[0] && w[1] <= r.end)
                    .fold(Style::default(), |acc, (_, s)| acc | *s);
                Segment {
                    len: w[1] - w[0],
                    style,
                }
            })
            .collect();
        Inline {
            text: self.text,
            segments,
            links: self.links,
            images: self.images,
            map: self.map.finish(),
        }
    }

    fn close(&mut self, open: Open) {
        let end = self.text.len();
        match open {
            Open::Style(style, start) => self.spans.push((start..end, style)),
            Open::Link(href, start) => {
                self.spans.push((start..end, Style::LINK));
                self.links.push(Link {
                    range: start..end,
                    href,
                    image: false,
                });
            }
            Open::Image(start, src) => {
                let has_alt = start != end;
                if !has_alt {
                    self.text.push_str("image");
                    self.map.push_synthetic("image".len());
                }
                let range = start..self.text.len();
                self.spans.push((range.clone(), Style::IMAGE));
                self.images.push(InlineImage {
                    range,
                    src,
                    dark: None,
                    size: (None, None),
                    has_alt,
                });
            }
        }
    }
}

struct Builder {
    base: usize,
    frames: Vec<Frame>,
    inline: Option<(Pending, InlineBuilder)>,
    code: Option<CodeBuilder>,
    /// The HTML block being read: its lines and where each came from.
    html: Option<(String, Vec<(usize, usize)>)>,
    /// Reads the inline HTML of the open text.
    inline_html: html::Reader,
    table: Option<TableBuilder>,
    /// Where the open list item starts, until its first block does.
    item_start: Option<usize>,
    /// Where the last piece of inline text ended.
    text_end: usize,
}

struct CodeBuilder {
    lang: Option<String>,
    text: String,
    map: SourceMapBuilder,
}

struct TableBuilder {
    aligns: Vec<Align>,
    header: Vec<Inline>,
    rows: Vec<Vec<Inline>>,
    row: Vec<Inline>,
}

impl Builder {
    fn new(base: usize) -> Self {
        Self {
            base,
            frames: vec![Frame::Root(Vec::new())],
            inline: None,
            code: None,
            html: None,
            inline_html: html::Reader::default(),
            table: None,
            item_start: None,
            text_end: 0,
        }
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush_implicit(0..0);
        while self.frames.len() > 1 {
            self.close_frame(0..0);
        }
        match self.frames.pop() {
            Some(Frame::Root(blocks)) => blocks,
            _ => Vec::new(),
        }
    }

    fn at(&self, range: Range<usize>) -> Range<usize> {
        self.base + range.start..self.base + range.end
    }

    fn push(&mut self, block: Block) {
        for frame in self.frames.iter_mut().rev() {
            match frame {
                Frame::Root(blocks) | Frame::Quote(blocks) => return blocks.push(block),
                Frame::Item(item) => return item.blocks.push(block),
                Frame::List { .. } => {}
            }
        }
    }

    /// Ends the text of a tight list item, which has no paragraph events, at
    /// an event of `range`: the item's end, or a block nested below the text.
    fn flush_implicit(&mut self, range: Range<usize>) {
        let start = self.item_start.take().unwrap_or(range.start);
        if matches!(self.inline, Some((Pending::Paragraph, _))) {
            // The text is its own range, not that of the nested block.
            self.end_inline(start..self.text_end.max(start));
        }
    }

    fn begin_inline(&mut self, pending: Pending) {
        self.inline_html = html::Reader::default();
        self.inline = Some((pending, InlineBuilder::default()));
    }

    fn end_inline(&mut self, range: Range<usize>) {
        let Some((pending, builder)) = self.inline.take() else {
            return;
        };
        if builder.is_empty() && !matches!(pending, Pending::Cell) {
            return;
        }
        let inline = builder.finish();
        let range = self.at(range);
        match pending {
            Pending::Paragraph => self.push(Block {
                range,
                kind: BlockKind::Paragraph(inline),
            }),
            Pending::Heading(level) => self.push(Block {
                range,
                kind: BlockKind::Heading(level, inline),
            }),
            Pending::Cell => {
                if let Some(table) = &mut self.table {
                    table.row.push(inline);
                }
            }
        }
    }

    fn close_frame(&mut self, range: Range<usize>) {
        let range = self.at(range);
        match self.frames.pop() {
            Some(Frame::Quote(blocks)) => self.push(Block {
                range,
                kind: BlockKind::Quote(blocks),
            }),
            Some(Frame::List { start, items }) => self.push(Block {
                range,
                kind: BlockKind::List { start, items },
            }),
            Some(Frame::Item(item)) => {
                if let Some(Frame::List { items, .. }) = self.frames.last_mut() {
                    items.push(item);
                }
            }
            Some(root @ Frame::Root(_)) => self.frames.push(root),
            None => {}
        }
    }

    /// Ends an HTML block at `range`: its images become a paragraph.
    fn end_html(&mut self, range: Range<usize>) {
        let Some((text, lines)) = self.html.take() else {
            return;
        };
        let images = html::Reader::default().read(&text);
        if images.is_empty() {
            return;
        }
        // The source from one image to the next stands for the image.
        let source = |at: usize| {
            let line = lines.partition_point(|(start, _)| *start <= at);
            lines[..line]
                .last()
                .map_or(range.start, |(start, from)| from + (at - start))
        };
        let mut starts: Vec<usize> = images.iter().map(|(at, _)| source(*at)).collect();
        starts.push(range.end.max(starts.last().copied().unwrap_or(0)));
        self.begin_inline(Pending::Paragraph);
        for (ix, (_, img)) in images.into_iter().enumerate() {
            let source = self.at(starts[ix]..starts[ix + 1]);
            let builder = self.inline_builder();
            if ix > 0 {
                builder.push_text(" ", source.start..source.start);
            }
            builder.push_html_image(img, source);
        }
        self.end_inline(range);
    }

    /// Text from `range` of this parse's source.
    fn text(&mut self, text: &str, range: Range<usize>) {
        let range = self.at(range);
        if let Some(code) = &mut self.code {
            code.text.push_str(text);
            code.map.push(text.len(), range);
        } else {
            self.inline_builder().push_text(text, range);
        }
    }

    /// The open inline builder, starting an implicit paragraph (tight list
    /// items) when none is open.
    fn inline_builder(&mut self) -> &mut InlineBuilder {
        &mut self
            .inline
            .get_or_insert_with(|| (Pending::Paragraph, InlineBuilder::default()))
            .1
    }

    fn open(&mut self, open: impl FnOnce(usize) -> Open) {
        let b = self.inline_builder();
        let start = b.text.len();
        b.open.push(open(start));
    }

    fn close_inline(&mut self) {
        if let Some((_, b)) = &mut self.inline
            && let Some(open) = b.open.pop()
        {
            b.close(open);
        }
    }

    fn event(&mut self, event: Event, range: Range<usize>, fence: usize) {
        if matches!(
            event,
            Event::Text(_)
                | Event::Code(_)
                | Event::InlineHtml(_)
                | Event::End(
                    TagEnd::Strong
                        | TagEnd::Emphasis
                        | TagEnd::Strikethrough
                        | TagEnd::Link
                        | TagEnd::Image
                )
        ) {
            self.text_end = range.end;
        }
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag, range),
            Event::Text(text) => self.text(&text, range),
            Event::Code(text) => {
                let source = self.at(code_span_content(&text, range, fence));
                let b = self.inline_builder();
                let start = b.text.len();
                b.push_text(&text, source);
                let end = b.text.len();
                b.spans.push((start..end, Style::CODE));
            }
            // Of raw HTML only the images are shown (`html`); the text
            // between inline tags and Markdown between HTML blocks stays.
            Event::Html(line) => {
                if let Some((text, lines)) = &mut self.html {
                    lines.push((text.len(), range.start));
                    text.push_str(&line);
                }
            }
            Event::InlineHtml(html) => {
                if is_line_break_tag(&html) {
                    self.text("\n", range);
                    return;
                }
                let images = self.inline_html.read(&html);
                let source = self.at(range);
                for (_, img) in images {
                    self.inline_builder().push_html_image(img, source.clone());
                }
            }
            Event::SoftBreak => self.text(" ", range),
            Event::HardBreak => self.text("\n", range),
            Event::Rule => {
                self.flush_implicit(range.clone());
                let range = self.at(range);
                self.push(Block {
                    range,
                    kind: BlockKind::Rule,
                });
            }
            Event::TaskListMarker(checked) => {
                if let Some(Frame::Item(item)) = self.frames.last_mut() {
                    item.checked = Some(checked);
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag, range: Range<usize>) {
        match tag {
            Tag::Paragraph => {
                self.flush_implicit(range);
                self.begin_inline(Pending::Paragraph);
            }
            Tag::Heading { level, .. } => {
                self.flush_implicit(range);
                self.begin_inline(Pending::Heading(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                }));
            }
            Tag::BlockQuote(_) => {
                self.flush_implicit(range);
                self.frames.push(Frame::Quote(Vec::new()));
            }
            Tag::CodeBlock(kind) => {
                self.flush_implicit(range);
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .map(|lang| lang.trim_matches(['{', '}', '.']).to_string())
                        .filter(|lang| !lang.is_empty()),
                    CodeBlockKind::Indented => None,
                };
                self.code = Some(CodeBuilder {
                    lang,
                    text: String::new(),
                    map: SourceMapBuilder::default(),
                });
            }
            Tag::HtmlBlock => {
                self.flush_implicit(range);
                self.html = Some(Default::default());
            }
            Tag::List(start) => {
                self.flush_implicit(range);
                self.frames.push(Frame::List {
                    start,
                    items: Vec::new(),
                });
            }
            Tag::Item => {
                self.item_start = Some(range.start);
                self.frames.push(Frame::Item(Item {
                    checked: None,
                    blocks: Vec::new(),
                }))
            }
            Tag::Table(aligns) => {
                self.flush_implicit(range);
                self.table = Some(TableBuilder {
                    aligns: aligns
                        .iter()
                        .map(|a| match a {
                            Alignment::Center => Align::Center,
                            Alignment::Right => Align::Right,
                            Alignment::None | Alignment::Left => Align::Left,
                        })
                        .collect(),
                    header: Vec::new(),
                    rows: Vec::new(),
                    row: Vec::new(),
                });
            }
            Tag::TableCell => self.begin_inline(Pending::Cell),
            Tag::Emphasis => self.open(|at| Open::Style(Style::EMPHASIS, at)),
            Tag::Strong => self.open(|at| Open::Style(Style::STRONG, at)),
            Tag::Strikethrough => self.open(|at| Open::Style(Style::STRIKE, at)),
            Tag::Link { dest_url, .. } => self.open(|at| Open::Link(dest_url.to_string(), at)),
            Tag::Image { dest_url, .. } => self.open(|at| Open::Image(at, dest_url.to_string())),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd, range: Range<usize>) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => self.end_inline(range),
            TagEnd::BlockQuote(_) | TagEnd::List(_) => {
                self.flush_implicit(range.clone());
                self.close_frame(range);
            }
            TagEnd::Item => {
                self.flush_implicit(range.clone());
                self.close_frame(range);
            }
            TagEnd::CodeBlock => {
                if let Some(code) = self.code.take() {
                    let range = self.at(range);
                    let text = code.text.trim_end_matches('\n').to_string();
                    let map = code.map.finish().truncated(text.len());
                    self.push(Block {
                        range,
                        kind: BlockKind::Code(Code {
                            lang: code.lang,
                            text,
                            map,
                        }),
                    });
                }
            }
            TagEnd::HtmlBlock => self.end_html(range),
            TagEnd::TableCell => self.end_inline(range),
            TagEnd::TableHead => {
                if let Some(table) = &mut self.table {
                    table.header = std::mem::take(&mut table.row);
                }
            }
            TagEnd::TableRow => {
                if let Some(table) = &mut self.table {
                    let row = std::mem::take(&mut table.row);
                    table.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    let range = self.at(range);
                    self.push(Block {
                        range,
                        kind: BlockKind::Table(Table {
                            aligns: table.aligns,
                            header: table.header,
                            rows: table.rows,
                            layout: Default::default(),
                        }),
                    });
                }
            }
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image => self.close_inline(),
            _ => {}
        }
    }
}

/// The source range of an inline code span's content: `range` without its
/// `fence` backticks on each side, and without the one space cmark strips on
/// each side when the content starts and ends with one.
fn code_span_content(text: &str, range: Range<usize>, fence: usize) -> Range<usize> {
    let inner = range.start + fence..range.end.saturating_sub(fence).max(range.start + fence);
    if inner.len() == text.len() + 2 {
        inner.start + 1..inner.end - 1
    } else {
        inner
    }
}

fn is_line_break_tag(html: &str) -> bool {
    let tag = html.trim().trim_start_matches('<').trim_end_matches('>');
    let tag = tag.trim_end_matches('/').trim();
    tag.eq_ignore_ascii_case("br")
}

#[cfg(test)]
#[path = "tests/parse.rs"]
mod tests;
