//! What the pull request and issue tabs have in common: the title row, a
//! comment's card, the sidebar's sections and the Nerve conversations that
//! mention the item. `prefix` starts the element ids.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledText, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{
    ConversationSummary, ConversationSummaryReferencesItem as Reference,
    ConversationSummaryReferencesItemRelationship as Relationship,
};
use nerve_ui::components::{
    Avatar, Button, ButtonLike, CopyButton, GroupLabel, IconButton, PageList,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use crate::activity::Indicator;
use crate::conversation_item::{ConversationItem, reference_tag, tooltip_lines};
use crate::conversation_list as model;
use crate::github::detail::{date_time, relative_age};
use crate::hub::Hub;
use crate::markdown::MarkdownDoc;
use crate::views::page_select::Region;

const VISIBLE_LINKED: usize = 3;
/// The reading column is never wider.
pub const MAIN_WIDTH: f32 = 48.;
pub const SIDEBAR_WIDTH: f32 = 18.;
/// From this pane width in rem, there is a sidebar.
pub const WIDE_PANE: f32 = 50.;

type Handler = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// The title with its number, beside copy link, open in browser and refresh.
pub struct TitleRow {
    pub prefix: &'static str,
    pub title: String,
    pub number: u64,
    pub url: Option<String>,
    pub refreshing: bool,
}

impl TitleRow {
    pub fn render(
        self,
        select: &Region,
        on_refresh: impl Fn(&mut Window, &mut App) + 'static,
        cx: &App,
    ) -> AnyElement {
        let Self {
            prefix,
            title,
            number,
            url,
            refreshing,
        } = self;
        let c = &cx.theme().colors;
        let id = move |part: &str| SharedString::from(format!("{prefix}-{part}"));
        // One run of text, so that the number wraps with the title.
        let mut heading = title;
        let number_at = heading.len();
        heading.push_str(&format!(" #{number}"));
        let number_style = HighlightStyle {
            color: Some(c.text.muted),
            ..Default::default()
        };
        let copy_url = url.clone().unwrap_or_default();
        h_flex()
            .items_start()
            .gap_2()
            .child(
                div()
                    .id(id("title"))
                    .role(gpui::Role::Heading)
                    .aria_label(heading.clone())
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Heading)
                    .text_color(c.text.default)
                    .child(
                        select.styled(
                            "title",
                            heading.clone().into(),
                            StyledText::new(heading.clone())
                                .with_highlights([(number_at..heading.len(), number_style)]),
                        ),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .child(
                        CopyButton::new(id("copy-link"), copy_url)
                            .label("Copy link")
                            .icon(IconName::Link),
                    )
                    .child(
                        IconButton::new(
                            id("open-browser"),
                            IconName::ExternalLink,
                            "Open in browser",
                        )
                        .on_click(move |_, _, cx| {
                            if let Some(url) = &url {
                                crate::markdown::links::open_web(url, cx);
                            }
                        }),
                    )
                    .child(
                        IconButton::new(id("refresh"), IconName::RefreshCw, "Refresh")
                            .disabled(refreshing)
                            .on_click(move |_, window, cx| on_refresh(window, cx)),
                    ),
            )
            .into_any_element()
    }
}

/// The time something was opened, with the date on hover.
pub fn opened_at(prefix: &'static str, select: &Region, at: &str, now: i64) -> AnyElement {
    div()
        .id(SharedString::from(format!("{prefix}-created")))
        .flex_none()
        .whitespace_nowrap()
        .tooltip(Tooltip::text(date_time(Some(at))))
        .child(select.text("created", relative_age(Some(at), now)))
        .into_any_element()
}

/// A comment or review: who and when above its text.
pub struct CommentCard<'a> {
    pub prefix: &'static str,
    pub id: String,
    pub author: Option<String>,
    pub at: String,
    /// A review's verdict.
    pub note: Option<(String, TextColor)>,
    pub url: Option<String>,
    /// Its text, a document of the page by `id`.
    pub body: Option<&'a MarkdownDoc>,
}

impl CommentCard<'_> {
    pub fn render(self, select: &Region, now: i64, cx: &mut App) -> AnyElement {
        let c = cx.theme().colors.clone();
        let (prefix, id) = (self.prefix, self.id);
        let name = |part: &str| ElementId::Name(format!("{prefix}-entry-{part}{id}").into());
        let text = |part: &str, text: String| select.text(format!("{part}-{id}"), text);
        h_flex()
            .id(name(""))
            .items_start()
            .gap_2()
            .py_2()
            .child(
                div()
                    .mt_1()
                    .child(Avatar::new(self.author.as_deref()).large()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .rounded(radius::MD)
                    .border_1()
                    .border_color(c.border.variant)
                    .bg(c.surface.card)
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .min_h(rems(2.))
                            .flex_wrap()
                            .gap_x_2()
                            .px_3()
                            .py_1()
                            .bg(c.element.background)
                            .child(text(
                                "author",
                                self.author.unwrap_or_else(|| "Deleted user".into()),
                            ))
                            .when_some(self.note, |el, (label, color)| {
                                el.child(
                                    div().text_color(color.hsla(cx)).child(text("note", label)),
                                )
                            })
                            .child(
                                div()
                                    .id(name("time-"))
                                    .text_color(c.text.muted)
                                    .tooltip(Tooltip::text(date_time(Some(&self.at))))
                                    .child(text("time", relative_age(Some(&self.at), now))),
                            )
                            .child(div().flex_1())
                            .when_some(self.url, |el, url| {
                                el.child(
                                    IconButton::new(
                                        name("open-"),
                                        IconName::ExternalLink,
                                        "Open on GitHub",
                                    )
                                    .on_click(
                                        move |_, _, cx| crate::markdown::links::open_web(&url, cx),
                                    ),
                                )
                            }),
                    )
                    .children(self.body.map(|doc| {
                        div()
                            .px_3()
                            .py_2()
                            .text_role(TextRole::Body)
                            .child(select.markdown(&id, doc, cx))
                    })),
            )
            .into_any_element()
    }
}

/// A caption above its content.
pub fn section(heading: GroupLabel, content: impl IntoElement) -> AnyElement {
    v_flex()
        .gap_1p5()
        .child(heading)
        .child(content)
        .into_any_element()
}

/// "2 reviewers · 1 label"; `None` when every count is zero.
pub fn counts_summary(counts: &[(usize, &str)]) -> Option<String> {
    let parts: Vec<String> = counts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, noun)| format!("{count} {noun}{}", if *count == 1 { "" } else { "s" }))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
}

/// The one line that opens the sidebar's sections in a narrow pane.
pub fn details_toggle(
    prefix: &'static str,
    summary: String,
    open: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let icon = if open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    h_flex()
        .child(
            ButtonLike::new(
                SharedString::from(format!("{prefix}-details-toggle")),
                format!("Details: {summary}"),
            )
            .muted()
            .expanded(open)
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(
                Icon::new(icon)
                    .size(IconSize::Small)
                    .color(TextColor::Muted),
            )
            .child(summary),
        )
        .into_any_element()
}

pub fn chevron() -> Icon {
    Icon::new(IconName::ChevronRight)
        .size(IconSize::Small)
        .color(TextColor::Muted)
}

/// A conversation that created or mentioned the item.
#[derive(PartialEq)]
pub struct Linked {
    conversation: Rc<ConversationSummary>,
    reference: Reference,
    indicator: Indicator,
    /// It has a tab.
    open: bool,
}

impl Linked {
    /// The conversations of `project` that reference `key`
    /// ([`resource_key`](crate::github::detail::resource_key)).
    pub fn find(hub: &Hub, project: &str, key: Option<String>, cx: &App) -> Vec<Self> {
        let Some(key) = key else {
            return Vec::new();
        };
        let open = hub.tabs(cx).conversations_of(project);
        model::linked(hub.conversations(project, cx), &key)
            .into_iter()
            .map(|(conversation, reference)| Self {
                indicator: hub.indicator(conversation, cx),
                open: open.contains(&conversation.id),
                conversation: Rc::new(conversation.clone()),
                reference: reference.clone(),
            })
            .collect()
    }
}

/// The linked conversations; the first few until `all`.
pub fn linked_list(
    prefix: &'static str,
    linked: &[Linked],
    all: bool,
    hub: &Entity<Hub>,
    on_more: Handler,
    cx: &App,
) -> AnyElement {
    let shown = if all {
        linked.len()
    } else {
        linked.len().min(VISIBLE_LINKED)
    };
    let hover = cx.theme().colors.ghost.hover;
    let rows: Vec<AnyElement> = linked
        .iter()
        .take(shown)
        .map(|item| {
            let conversation = &item.conversation;
            let (hub, id) = (hub.clone(), conversation.id.clone());
            let relationship = match item.reference.relationship {
                Relationship::Created => "Created",
                Relationship::Referenced => "Referenced",
            };
            let tooltip = tooltip_lines(conversation, item.indicator);
            div()
                .id(SharedString::from(format!("{prefix}-linked-{id}")))
                .role(gpui::Role::Button)
                .aria_label(format!("{relationship} in {}", tooltip.join(", ")))
                .tab_index(0)
                .px_3()
                .py_2()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .focus_visible(move |s| s.bg(hover))
                .tooltip(Tooltip::text(tooltip.join("\n")))
                .on_click(move |_, _, cx| {
                    hub.update(cx, |hub, cx| hub.open_conversation(id.clone(), cx))
                })
                .child(
                    ConversationItem::new(conversation.clone(), item.indicator)
                        .open(item.open)
                        .tags([reference_tag(
                            relationship.into(),
                            &item.reference,
                            false,
                            cx,
                        )]),
                )
                .into_any_element()
        })
        .collect();
    let id = |part: &str| SharedString::from(format!("{prefix}-{part}"));
    v_flex()
        .gap_1p5()
        .child(GroupLabel::new("Nerve conversations").flush())
        .child(PageList::new(id("linked"), "Nerve conversations").rows(rows))
        .when(linked.len() > VISIBLE_LINKED, |el| {
            let label = if all {
                "Show fewer".to_string()
            } else {
                format!("Show {} more", linked.len() - VISIBLE_LINKED)
            };
            el.child(
                h_flex().child(
                    Button::new(id("linked-more"), label)
                        .on_click(move |_, window, cx| on_more(window, cx)),
                ),
            )
        })
        .into_any_element()
}
