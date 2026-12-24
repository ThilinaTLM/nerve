//! "What it can do" and "Source" of a reviewed item, shared by the review
//! dialog and the item's Settings page.

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, StyledText, TextRun, Window, div, rems,
};
use nerve_client::contracts::{
    ConfigurationReviewDetailItemsItem as Item, ConfigurationReviewDetailSourcesItem as Source,
};
use nerve_ui::prelude::*;
use nerve_ui::style::FONT_MONO;

use crate::review::format::{
    SOURCE_COLLAPSE_AFTER, SOURCE_PREVIEW, code_spans, ordered_items, ordered_sources,
};

pub type OpenSource = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// "What it can do": the daemon's sentences, broad ones marked.
pub fn capability_list(items: &[Item], highlight: bool, window: &Window, cx: &App) -> AnyElement {
    let c = cx.theme().colors.clone();
    if items.is_empty() {
        return div()
            .text_color(c.text.muted)
            .child("Nothing to report.")
            .into_any_element();
    }
    v_flex()
        .id("review-items")
        .role(Role::List)
        .aria_label("What it can do")
        .gap_1()
        .children(
            ordered_items(items)
                .into_iter()
                .enumerate()
                .map(|(ix, item)| {
                    let marker = if item.broad {
                        div()
                            .id(("review-broad", ix))
                            .role(Role::Image)
                            .aria_label("Broad")
                            .child(
                                Icon::new(IconName::TriangleAlert)
                                    .size(IconSize::Small)
                                    .color(if highlight {
                                        TextColor::from(Tone::Warning)
                                    } else {
                                        TextColor::Muted
                                    }),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .size(rems(0.25))
                            .rounded_full()
                            .bg(c.text.muted)
                            .into_any_element()
                    };
                    h_flex()
                        .id(("review-item", ix))
                        .role(Role::ListItem)
                        .aria_label(SharedString::from(item.text.replace('`', "")))
                        .items_start()
                        .gap_2()
                        .child(
                            div()
                                .flex_none()
                                .w(rems(0.875))
                                .h(rems(1.25))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(marker),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(code_text(&item.text, window, cx)),
                        )
                        .when(item.new, |el| el.child(Badge::new("New").tone(Tone::Info)))
                }),
        )
        .into_any_element()
}

/// "Source" on the item's Settings page: a card like the page's others.
pub fn source_list(
    sources: &[Source],
    highlight: bool,
    all: bool,
    open: Option<OpenSource>,
    toggle: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let rows = source_rows(sources, highlight, all, open, toggle, cx);
    source_box()
        .border_1()
        .border_color(c.border.default)
        .bg(c.surface.card)
        .children(rows.into_iter().enumerate().map(|(ix, row)| {
            div()
                .when(ix > 0, |el| el.border_t_1().border_color(c.border.default))
                .child(row)
        }))
        .into_any_element()
}

/// "Source" in the review dialog: a read-only block on the dialog's surface.
pub fn source_block(
    sources: &[Source],
    highlight: bool,
    all: bool,
    open: Option<OpenSource>,
    toggle: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    source_box()
        .bg(cx.theme().colors.surface.field)
        .children(source_rows(sources, highlight, all, open, toggle, cx))
        .into_any_element()
}

fn source_box() -> gpui::Stateful<gpui::Div> {
    v_flex()
        .id("review-sources")
        .role(Role::List)
        .aria_label("Source")
        .rounded(nerve_ui::style::radius::MD)
}

/// The files the decision covers. `open` makes each row open its file; long
/// lists collapse until `toggle`.
fn source_rows(
    sources: &[Source],
    highlight: bool,
    all: bool,
    open: Option<OpenSource>,
    toggle: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Vec<AnyElement> {
    let c = cx.theme().colors.clone();
    let ordered = ordered_sources(sources);
    let total = ordered.len();
    let collapsible = total > SOURCE_COLLAPSE_AFTER;
    let take = if collapsible && !all {
        SOURCE_PREVIEW
    } else {
        total
    };
    let mut rows: Vec<AnyElement> = ordered
        .into_iter()
        .take(take)
        .enumerate()
        .map(|(ix, source)| {
            let script = source.script == Some(true);
            let row = h_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .child(
                    Icon::new(if script {
                        IconName::FileCode
                    } else {
                        IconName::FileText
                    })
                    .size(IconSize::Small)
                    .color(TextColor::Muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(FONT_MONO)
                        .child(source.label.clone()),
                )
                .when(script, |el| {
                    el.child(Badge::new("Script").tone(if highlight {
                        Tone::Warning
                    } else {
                        Tone::Neutral
                    }))
                });
            let Some(open) = open.clone() else {
                return h_flex()
                    .h(rems(1.75))
                    .px_2p5()
                    .child(row)
                    .into_any_element();
            };
            let path = source.path.clone();
            ButtonLike::new(("review-source", ix), format!("Open {}", source.label))
                .size(ControlSize::Large)
                .full_width()
                .tooltip(format!("Open {}", source.path), None)
                .child(row)
                .child(
                    Icon::new(IconName::ExternalLink)
                        .size(IconSize::Small)
                        .color(TextColor::Muted),
                )
                .on_click(move |_, window, cx| open(path.clone(), window, cx))
                .into_any_element()
        })
        .collect();
    if total == 0 {
        rows.push(
            div()
                .px_2p5()
                .py_1p5()
                .text_color(c.text.muted)
                .child("No files.")
                .into_any_element(),
        );
    }
    if collapsible {
        let hidden = total - SOURCE_PREVIEW;
        let label = if all {
            "Show fewer".to_string()
        } else {
            format!(
                "Show {hidden} more {}",
                if hidden == 1 { "file" } else { "files" }
            )
        };
        rows.push(
            ButtonLike::new("review-more-sources", SharedString::from(label.clone()))
                .size(ControlSize::Large)
                .full_width()
                .expanded(all)
                .child(div().flex_1().text_color(c.text.muted).child(label))
                .on_click(move |_, window, cx| toggle(window, cx))
                .into_any_element(),
        );
    }
    rows
}

/// A sentence from the daemon, with `code` spans shown as inline code.
fn code_text(text: &str, window: &Window, cx: &App) -> StyledText {
    let c = &cx.theme().colors;
    let plain = window.text_style().font();
    let mut mono = plain.clone();
    mono.family = FONT_MONO.into();
    let mut shown = String::new();
    let mut runs = Vec::new();
    for (part, code) in code_spans(text) {
        shown.push_str(part);
        runs.push(TextRun {
            len: part.len(),
            font: if code { mono.clone() } else { plain.clone() },
            color: c.text.default,
            background_color: code.then_some(c.element.background),
            underline: None,
            strikethrough: None,
        });
    }
    StyledText::new(shown).with_runs(runs)
}
