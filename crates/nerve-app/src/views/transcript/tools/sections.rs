//! The body sections of a tool card, one renderer per `presentation::Section`
//! (`ToolArgumentBody`, `DiffSections`, `ToolOutputBlock` and the result views
//! of `tools/tool-call/` on the web). Each returns one or more sheet sections.

use gpui::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, rems,
};
use nerve_ui::prelude::*;

use super::super::select::slots;
use super::card::{OpenTarget, caption, note, section};
use super::image::ResultImage;
use super::output::OutputBlock;
use super::presentation::COLLAPSED_LINES;
use super::presentation::arguments::DiffSection;
use super::presentation::view::OpStatus;
use super::presentation::{EntryKindView, KeyValue, LsEntry, MatchGroup, Section};
use super::skeleton::diff_bars;
use crate::markdown::MarkdownDoc;

/// Width of the line-number column of grep rows (`3rem`).
const LINE_COLUMN: gpui::Rems = rems(3.);
/// Generic result text clamps to this many lines (`line-clamp-6`).
const TEXT_LINES: usize = 6;

/// Renders `section` as sheet sections. `id` prefixes element ids;
/// `expanded` shows everything.
pub fn render(
    id: &str,
    ix: usize,
    section_data: &Section,
    expanded: bool,
    cx: &App,
) -> Vec<AnyElement> {
    let key = |part: &str| ElementId::Name(format!("{id}:{ix}:{part}").into());
    match section_data {
        Section::Code {
            label,
            text,
            language,
            tail,
        } => vec![
            section()
                .when_some(*label, |el, label| el.child(caption(label, cx)))
                .child(
                    OutputBlock::new(key("code"), text.clone())
                        .language(*language)
                        .direction(if *tail {
                            super::Direction::Tail
                        } else {
                            super::Direction::Head
                        })
                        .expanded(expanded)
                        .selectable(cx),
                )
                .into_any_element(),
        ],
        Section::Output { label, text, live } => vec![
            section()
                .when_some(*label, |el, label| el.child(caption(label, cx)))
                .child(
                    OutputBlock::new(key("output"), text.clone())
                        .terminal()
                        .tail()
                        .live(*live)
                        .expanded(expanded)
                        .selectable(cx),
                )
                .into_any_element(),
        ],
        Section::Diffs { sections, tail } => sections
            .iter()
            .map(|diff| {
                diff_section(
                    &key(&format!("diff{}", diff.index)),
                    diff,
                    *tail,
                    expanded,
                    cx,
                )
            })
            .collect(),
        Section::Markdown(text) => vec![
            section()
                .text_role(TextRole::Body)
                .child(slots::markdown(&MarkdownDoc::new(text, false), cx))
                .into_any_element(),
        ],
        Section::Text { label, text } => vec![text_section(*label, text, expanded, cx)],
        Section::KeyValues { label, items } => vec![
            section()
                .when_some(*label, |el, label| el.child(caption(label, cx)))
                .child(key_values(items, cx))
                .into_any_element(),
        ],
        Section::Matches(groups) => matches(id, ix, groups, expanded, cx),
        Section::Paths(paths) => vec![paths_section(id, ix, paths, expanded, cx)],
        Section::Entries(entries) => vec![entries_section(id, ix, entries, expanded, cx)],
        Section::Image(image) => vec![
            div()
                .p_2()
                .child(ResultImage::new(image.asset_id.clone()))
                .into_any_element(),
        ],
        Section::Empty(text) => vec![note(*text, cx)],
    }
}

/// One edit operation: its caption (`Edit 2`, `· failed`) and its diff, or
/// skeleton bars until its text streams in.
fn diff_section(
    id: &ElementId,
    diff: &DiffSection,
    tail: bool,
    expanded: bool,
    cx: &App,
) -> AnyElement {
    let c = &cx.theme().colors;
    let failed = diff.status == Some(OpStatus::Failed);
    let suffix = match diff.status {
        Some(OpStatus::Failed) => Some("failed"),
        Some(OpStatus::NotApplied) => Some("not applied"),
        _ => None,
    };
    let caption_text = match (&diff.caption, suffix) {
        (Some(caption), Some(suffix)) => Some(format!("{caption} · {suffix}")),
        (Some(caption), None) => Some(caption.clone()),
        (None, Some(suffix)) => Some(suffix.to_string()),
        (None, None) => None,
    };
    section()
        .gap_1()
        .when_some(caption_text, |el, text| {
            el.child(
                div()
                    .text_role(TextRole::Ui)
                    .text_color(if failed {
                        c.destructive.fg
                    } else {
                        c.text.muted
                    })
                    .child(text),
            )
        })
        .child(match &diff.text {
            None => diff_bars(cx),
            Some(text) => OutputBlock::new(id.clone(), text.clone())
                .diff()
                .direction(if tail {
                    super::Direction::Tail
                } else {
                    super::Direction::Head
                })
                .expanded(expanded)
                .selectable(cx)
                .into_any_element(),
        })
        .into_any_element()
}

/// The first `lines` lines of `text`, with an ellipsis line when cut.
fn clamp_lines(text: &str, lines: usize) -> String {
    let mut iter = text.lines();
    let mut out: Vec<&str> = iter.by_ref().take(lines).collect();
    if iter.next().is_some() {
        out.push("…");
    }
    out.join("\n")
}

fn text_section(label: Option<&str>, text: &str, expanded: bool, cx: &App) -> AnyElement {
    let shown = if expanded {
        text.to_string()
    } else {
        clamp_lines(text, TEXT_LINES)
    };
    section()
        .when_some(label, |el, label| el.child(caption(label.to_string(), cx)))
        .child(
            div()
                .text_role(TextRole::Ui)
                .line_height(rems(1.25))
                .text_color(cx.theme().colors.text.default)
                .child(slots::text(shown, cx)),
        )
        .into_any_element()
}

/// Label / value rows (`key-values`): the label column sizes to its widest
/// label, values wrap.
fn key_values(items: &[KeyValue], cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    v_flex()
        .gap_1()
        .text_role(TextRole::Ui)
        .children(items.iter().enumerate().map(|(ix, item)| {
            h_flex()
                .items_start()
                .gap_3()
                .child(
                    div()
                        .flex_none()
                        .min_w(rems(5.))
                        .text_color(c.text.muted)
                        .child(item.label.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(item.mono, |el| el.font_mono())
                        .text_color(if item.warning {
                            c.warning.fg
                        } else {
                            c.text.default
                        })
                        .child(slots::line(ix, item.value.clone(), false, cx)),
                )
        }))
        .into_any_element()
}

/// A path that opens on click: accent until hovered. `ix` is its place in
/// its list.
fn path_link(
    id: ElementId,
    ix: usize,
    text: SharedString,
    target: OpenTarget,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let c = &cx.theme().colors;
    let hover = c.text.default;
    div()
        .id(id)
        .role(gpui::Role::Link)
        .aria_label(text.clone())
        .cursor_pointer()
        .text_color(c.text.accent)
        .hover(move |st| st.text_color(hover))
        .on_click(move |_, _, cx| target.open(cx))
        .child(slots::line(ix, text, true, cx))
}

/// Grep: one section per file, its path then `line │ text` rows; the first
/// [`COLLAPSED_LINES`] matches across files unless expanded.
fn matches(
    id: &str,
    ix: usize,
    groups: &[MatchGroup],
    expanded: bool,
    cx: &App,
) -> Vec<AnyElement> {
    let c = cx.theme().colors.clone();
    let mut shown = 0;
    let mut out = Vec::new();
    for (g, group) in groups.iter().enumerate() {
        if !expanded && shown >= COLLAPSED_LINES {
            break;
        }
        let take = if expanded {
            group.matches.len()
        } else {
            (COLLAPSED_LINES - shown).min(group.matches.len())
        };
        shown += take;
        let rows = group.matches[..take].iter().enumerate().map(|(m, hit)| {
            let target = OpenTarget::Path {
                path: hit.open_path.clone(),
                line: Some(hit.line),
            };
            let hover = c.text.accent;
            h_flex()
                .id(ElementId::Name(format!("{id}:{ix}:m{g}:{m}").into()))
                .role(gpui::Role::Link)
                .aria_label(format!("Open {}:{}", group.path, hit.line))
                .items_start()
                .gap_2()
                .cursor_pointer()
                .group("match")
                .on_click(move |_, _, cx| target.open(cx))
                .child(
                    div()
                        .flex_none()
                        .w(LINE_COLUMN)
                        .flex()
                        .justify_end()
                        .text_color(c.text.muted)
                        .child(hit.line.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(c.text.default)
                        .group_hover("match", move |st| st.text_color(hover))
                        .child(slots::line(m + 1, hit.text.clone(), true, cx)),
                )
        });
        out.push(
            section()
                .font_mono()
                .text_size(TextRole::Code.size())
                .line_height(rems(1.125))
                .child(
                    path_link(
                        ElementId::Name(format!("{id}:{ix}:g{g}").into()),
                        0,
                        group.path.clone().into(),
                        OpenTarget::Path {
                            path: group.open_path.clone(),
                            line: None,
                        },
                        cx,
                    )
                    .font_weight(FontWeight::MEDIUM),
                )
                .children(rows)
                .into_any_element(),
        );
    }
    out
}

/// Find: matching paths, each opening its file.
fn paths_section(
    id: &str,
    ix: usize,
    paths: &[(String, String)],
    expanded: bool,
    cx: &App,
) -> AnyElement {
    let count = if expanded {
        paths.len()
    } else {
        paths.len().min(COLLAPSED_LINES)
    };
    section()
        .font_mono()
        .text_size(TextRole::Code.size())
        .line_height(rems(1.0625))
        .children(paths[..count].iter().enumerate().map(|(p, (path, open))| {
            path_link(
                ElementId::Name(format!("{id}:{ix}:p{p}").into()),
                p,
                path.clone().into(),
                OpenTarget::Path {
                    path: open.clone(),
                    line: None,
                },
                cx,
            )
        }))
        .into_any_element()
}

/// Ls: entries (directories first, as presented) with a folder or file icon;
/// files open on click.
fn entries_section(
    id: &str,
    ix: usize,
    entries: &[LsEntry],
    expanded: bool,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let count = if expanded {
        entries.len()
    } else {
        entries.len().min(COLLAPSED_LINES)
    };
    section()
        .font_mono()
        .text_size(TextRole::Code.size())
        .line_height(rems(1.25))
        .children(entries[..count].iter().enumerate().map(|(e, entry)| {
            let icon = match entry.kind {
                EntryKindView::Directory => IconName::Folder,
                _ => IconName::File,
            };
            let name: AnyElement = match entry.kind {
                EntryKindView::File => path_link(
                    ElementId::Name(format!("{id}:{ix}:e{e}").into()),
                    e,
                    entry.path.clone().into(),
                    OpenTarget::Path {
                        path: entry.open_path.clone(),
                        line: None,
                    },
                    cx,
                )
                .into_any_element(),
                _ => div()
                    .text_color(c.text.default)
                    .child(slots::line(e, entry.path.clone(), false, cx))
                    .into_any_element(),
            };
            h_flex()
                .items_start()
                .gap_1p5()
                .child(
                    div()
                        .flex_none()
                        .w(px(12.))
                        .h(rems(1.25))
                        .flex()
                        .items_center()
                        .child(Icon::new(icon).size(IconSize::XSmall)),
                )
                .child(div().flex_1().min_w_0().child(name))
        }))
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/sections.rs"]
mod tests;
