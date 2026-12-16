//! A small Markdown renderer for transcript prose: paragraphs, headings,
//! lists, quotes, rules, fenced code and inline strong/emphasis/code/links.

use std::ops::Range;

use gpui::{
    AnyElement, App, FontStyle, FontWeight, HighlightStyle, IntoElement, ParentElement,
    SharedString, Styled, StyledText, div, px,
};
use nerve_ui::style::radius;
use nerve_ui::{ActiveTheme, StyledExt, TextRole};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone, PartialEq)]
enum Block {
    Paragraph(Inline),
    Heading(u8, Inline),
    Code(String),
    ListItem {
        depth: usize,
        marker: String,
        content: Inline,
    },
    Quote(Inline),
    Rule,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Inline {
    text: String,
    spans: Vec<(Range<usize>, Span)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Span {
    Strong,
    Emphasis,
    Code,
    Link,
}

fn parse(source: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut inline = Inline::default();
    let mut open: Vec<(Span, usize)> = Vec::new();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut item_marker: Option<String> = None;
    let mut in_code = false;
    let mut code = String::new();
    let mut quote_depth = 0;
    let mut heading: Option<u8> = None;

    let flush = |inline: &mut Inline,
                 blocks: &mut Vec<Block>,
                 lists: &Vec<Option<u64>>,
                 item_marker: &mut Option<String>,
                 heading: Option<u8>,
                 quote: bool| {
        if inline.text.trim().is_empty() && item_marker.is_none() {
            *inline = Inline::default();
            return;
        }
        let content = std::mem::take(inline);
        if let Some(level) = heading {
            blocks.push(Block::Heading(level, content));
        } else if let Some(marker) = item_marker.take() {
            blocks.push(Block::ListItem {
                depth: lists.len().saturating_sub(1),
                marker,
                content,
            });
        } else if quote {
            blocks.push(Block::Quote(content));
        } else {
            blocks.push(Block::Paragraph(content));
        }
    };

    for event in Parser::new_ext(
        source,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES,
    ) {
        match event {
            Event::Start(Tag::CodeBlock(_)) => {
                flush(
                    &mut inline,
                    &mut blocks,
                    &lists,
                    &mut item_marker,
                    heading,
                    quote_depth > 0,
                );
                in_code = true;
                code.clear();
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code = false;
                blocks.push(Block::Code(code.trim_end_matches('\n').to_string()));
            }
            Event::Text(text) if in_code => code.push_str(&text),
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                });
            }
            Event::End(TagEnd::Heading(_)) => {
                flush(
                    &mut inline,
                    &mut blocks,
                    &lists,
                    &mut item_marker,
                    heading,
                    false,
                );
                heading = None;
            }
            Event::Start(Tag::List(start)) => {
                flush(
                    &mut inline,
                    &mut blocks,
                    &lists,
                    &mut item_marker,
                    heading,
                    quote_depth > 0,
                );
                lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                flush(
                    &mut inline,
                    &mut blocks,
                    &lists,
                    &mut item_marker,
                    heading,
                    quote_depth > 0,
                );
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                flush(
                    &mut inline,
                    &mut blocks,
                    &lists,
                    &mut item_marker,
                    heading,
                    quote_depth > 0,
                );
                item_marker = Some(match lists.last_mut() {
                    Some(Some(n)) => {
                        let marker = format!("{n}.");
                        *n += 1;
                        marker
                    }
                    _ => "•".to_string(),
                });
            }
            Event::End(TagEnd::Item) | Event::End(TagEnd::Paragraph) => {
                flush(
                    &mut inline,
                    &mut blocks,
                    &lists,
                    &mut item_marker,
                    heading,
                    quote_depth > 0,
                );
            }
            Event::Start(Tag::BlockQuote(_)) => quote_depth += 1,
            Event::End(TagEnd::BlockQuote(_)) => quote_depth -= 1,
            Event::Start(Tag::Strong) => open.push((Span::Strong, inline.text.len())),
            Event::Start(Tag::Emphasis) => open.push((Span::Emphasis, inline.text.len())),
            Event::Start(Tag::Link { .. }) => open.push((Span::Link, inline.text.len())),
            Event::End(TagEnd::Strong)
            | Event::End(TagEnd::Emphasis)
            | Event::End(TagEnd::Link) => {
                if let Some((span, start)) = open.pop() {
                    inline.spans.push((start..inline.text.len(), span));
                }
            }
            Event::Code(text) => {
                let start = inline.text.len();
                inline.text.push_str(&text);
                inline.spans.push((start..inline.text.len(), Span::Code));
            }
            Event::Text(text) => inline.text.push_str(&text),
            Event::SoftBreak => inline.text.push(' '),
            Event::HardBreak => inline.text.push('\n'),
            Event::Rule => {
                flush(
                    &mut inline,
                    &mut blocks,
                    &lists,
                    &mut item_marker,
                    heading,
                    quote_depth > 0,
                );
                blocks.push(Block::Rule);
            }
            // Table cells read as plain text separated by spaces.
            Event::End(TagEnd::TableCell) => inline.text.push_str("  "),
            Event::End(TagEnd::TableRow) | Event::End(TagEnd::TableHead) => inline.text.push('\n'),
            _ => {}
        }
    }
    flush(
        &mut inline,
        &mut blocks,
        &lists,
        &mut item_marker,
        heading,
        false,
    );
    blocks
}

fn styled(inline: Inline, cx: &App) -> StyledText {
    let c = &cx.theme().colors;
    let highlights: Vec<_> = inline
        .spans
        .into_iter()
        .filter(|(range, _)| !range.is_empty())
        .map(|(range, span)| {
            let style = match span {
                Span::Strong => HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..Default::default()
                },
                Span::Emphasis => HighlightStyle {
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                },
                Span::Code => HighlightStyle {
                    background_color: Some(c.surface.well),
                    color: Some(c.text.default),
                    ..Default::default()
                },
                Span::Link => HighlightStyle {
                    color: Some(c.text.accent),
                    ..Default::default()
                },
            };
            (range, style)
        })
        .collect();
    StyledText::new(SharedString::from(inline.text)).with_highlights(highlights)
}

/// Renders Markdown as a column of blocks in the body text role.
pub fn render(source: &str, cx: &App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let blocks = parse(source);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .text_role(TextRole::Body)
        .text_color(c.text.default)
        .children(blocks.into_iter().map(|block| {
            match block {
                Block::Paragraph(inline) => div().child(styled(inline, cx)).into_any_element(),
                Block::Heading(level, inline) => div()
                    .pt_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when_title(level)
                    .child(styled(inline, cx))
                    .into_any_element(),
                Block::Code(code) => div()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(radius::LG)
                    .bg(c.surface.well)
                    .border_1()
                    .border_color(c.border.variant)
                    .font_mono()
                    .text_role(TextRole::Ui)
                    .child(code)
                    .into_any_element(),
                Block::ListItem {
                    depth,
                    marker,
                    content,
                } => div()
                    .flex()
                    .gap_2()
                    .pl(px(4. + 18. * depth as f32))
                    .child(
                        div()
                            .flex_none()
                            .min_w(px(14.))
                            .text_color(c.text.muted)
                            .child(marker),
                    )
                    .child(div().flex_1().min_w_0().child(styled(content, cx)))
                    .into_any_element(),
                Block::Quote(inline) => div()
                    .pl_3()
                    .border_l_2()
                    .border_color(c.border.default)
                    .text_color(c.text.muted)
                    .child(styled(inline, cx))
                    .into_any_element(),
                Block::Rule => div()
                    .h(px(1.))
                    .w_full()
                    .bg(c.border.variant)
                    .into_any_element(),
            }
        }))
        .into_any_element()
}

trait HeadingExt: Styled + Sized {
    fn when_title(self, level: u8) -> Self {
        if level <= 2 {
            self.text_role(TextRole::Heading)
        } else {
            self
        }
    }
}

impl<E: Styled> HeadingExt for E {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blocks_and_inline_spans() {
        let blocks = parse(
            "# Title\n\nSome **bold** and `code`.\n\n- one\n- two\n\n```rust\nfn main() {}\n```\n",
        );
        assert!(matches!(&blocks[0], Block::Heading(1, inline) if inline.text == "Title"));
        let Block::Paragraph(p) = &blocks[1] else {
            panic!("{:?}", blocks[1])
        };
        assert_eq!(p.text, "Some bold and code.");
        assert_eq!(p.spans, vec![(5..9, Span::Strong), (14..18, Span::Code)]);
        assert!(
            matches!(&blocks[2], Block::ListItem { marker, content, .. } if marker == "•" && content.text == "one")
        );
        assert!(matches!(&blocks[4], Block::Code(code) if code == "fn main() {}"));
    }

    #[test]
    fn numbers_ordered_lists() {
        let blocks = parse("3. a\n4. b\n");
        assert!(matches!(&blocks[0], Block::ListItem { marker, .. } if marker == "3."));
        assert!(matches!(&blocks[1], Block::ListItem { marker, .. } if marker == "4."));
    }
}
