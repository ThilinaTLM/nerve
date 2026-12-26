//! The Conversation tab: the description and activity, beside a sidebar with
//! the Status card, reviewers, labels and the Nerve conversations that
//! mention the PR. A narrow pane has the Status card above the description
//! and the rest collapsed into one line.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{
    ConversationSummary, ConversationSummaryReferencesItem as Reference,
    ConversationSummaryReferencesItemRelationship as Relationship, GithubPrConversation,
    GithubPrCore, GithubPrOverviewLabelsItem,
};
use nerve_ui::components::{
    Avatar, Badge, Button, ButtonLike, DetailRow, GroupLabel, IconButton, PageList, ScrollbarExt,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::{PrTab, PullRequestPane};
use crate::activity::Indicator;
use crate::conversation_item::{ConversationItem, reference_tag, tooltip_lines};
use crate::conversation_list as model;
use crate::git_ui::pr_card::run_glyph;
use crate::github::detail::{
    Entry, Reviewer, ReviewerState, Tone as ReviewTone, date_time, relative_age, resource_key,
    review_label, reviewers, timeline,
};
use crate::github::status::{self, Mark};
use crate::model::assign;
use crate::relative_time::now_ms;

const VISIBLE_LINKED: usize = 3;
/// The reading column is never wider.
const MAIN_WIDTH: f32 = 48.;
const SIDEBAR_WIDTH: f32 = 18.;

fn review_color(tone: ReviewTone) -> TextColor {
    match tone {
        ReviewTone::Success => Tone::Success.into(),
        ReviewTone::Warning => Tone::Warning.into(),
        ReviewTone::Muted => TextColor::Muted,
    }
}

impl PullRequestPane {
    pub(super) fn conversation_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let handle = self.scroll_handle(PrTab::Conversation);
        let content = match (&self.conversation.data, self.conversation.failed) {
            (Some(_), _) => self.conversation_body(cx),
            (None, true) => self.unavailable("Conversation", PrTab::Conversation, cx),
            (None, false) => self.skeleton("Loading conversation", 4, cx),
        };
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("pr-conversation-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .child(content),
            )
            .vertical_scrollbar("pr-conversation-scrollbar", &handle)
            .into_any_element()
    }

    fn conversation_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (Some(core), Some(conversation)) =
            (self.core.data.clone(), self.conversation.data.clone())
        else {
            return div().into_any_element();
        };
        let details = Details {
            people: reviewers(
                Some(&conversation),
                self.overview.data.as_ref(),
                core.author.as_deref(),
            ),
            labels: self
                .overview
                .data
                .as_ref()
                .map(|o| o.labels.clone())
                .unwrap_or_default(),
            linked: self.linked.len(),
        };
        let status = self.status_card(&core, cx);
        let main = v_flex()
            .flex_1()
            .min_w_0()
            .max_w(rems(MAIN_WIDTH))
            .gap_8()
            .child(self.description(&conversation, cx))
            .child(self.activity(&conversation, cx));
        if self.wide {
            return h_flex()
                .items_start()
                .gap_8()
                .px_4()
                .pt_4()
                .pb_10()
                .child(main)
                .child(
                    v_flex()
                        .id("pr-sidebar")
                        .role(gpui::Role::Complementary)
                        .aria_label("Details")
                        .flex_none()
                        .w(rems(SIDEBAR_WIDTH))
                        .gap_5()
                        .child(status)
                        .children(self.details(&details, cx)),
                )
                .into_any_element();
        }
        v_flex()
            .gap_4()
            .px_4()
            .pt_4()
            .pb_10()
            .child(
                v_flex()
                    .max_w(rems(MAIN_WIDTH))
                    .gap_2()
                    .child(status)
                    .children(self.collapsed_details(&details, cx)),
            )
            .child(main)
            .into_any_element()
    }

    fn description(&self, conversation: &GithubPrConversation, cx: &Context<Self>) -> AnyElement {
        match self.docs.get("body") {
            Some(doc) if !conversation.body.trim().is_empty() => div()
                .text_role(TextRole::Body)
                .child(doc.render(cx))
                .into_any_element(),
            _ => Label::new("No description provided.")
                .color(TextColor::Muted)
                .into_any_element(),
        }
    }

    fn activity(&self, conversation: &GithubPrConversation, cx: &mut Context<Self>) -> AnyElement {
        let entries = timeline(conversation);
        if entries.is_empty() {
            return Label::new("No comments or reviews yet.")
                .color(TextColor::Muted)
                .into_any_element();
        }
        let now = now_ms();
        v_flex()
            .gap_1p5()
            .child(GroupLabel::new("Activity").flush())
            .children(
                entries
                    .iter()
                    .map(|entry| self.timeline_entry(entry, now, cx)),
            )
            .into_any_element()
    }

    /// What keeps an open PR from merging, or how it ended.
    fn status_card(&self, core: &GithubPrCore, cx: &Context<Self>) -> AnyElement {
        let overview = self.overview.data.as_ref();
        let checks = self.checks_data(cx);
        let mut heading = GroupLabel::new("Status").flush();
        if let Some((verdict, tone)) = status::verdict(core, overview, checks.as_ref()) {
            heading = heading.trailing(
                Label::new(verdict)
                    .role(TextRole::Caption)
                    .color(TextColor::from(tone)),
            );
        }
        let lines = status::lines(
            core,
            overview,
            checks.as_ref(),
            self.overview.failed,
            now_ms(),
        );
        let rows = lines.into_iter().enumerate().map(|(ix, line)| {
            let opens = line.is_checks();
            let mark = match line.mark {
                Mark::Icon(icon, tone) => Icon::new(icon)
                    .size(IconSize::Medium)
                    .color(if tone == Tone::Neutral {
                        TextColor::Muted
                    } else {
                        tone.into()
                    })
                    .into_any_element(),
                Mark::Checks(group) => run_glyph(group, IconSize::Medium),
            };
            let label = format!("{}. Show checks", line.title);
            let mut row = DetailRow::new(format!("pr-status-{ix}"), line.title).leading(mark);
            if let Some(detail) = line.detail {
                row = row.detail(detail);
            }
            if opens {
                let pane = cx.entity().downgrade();
                row = row.trailing(chevron()).on_open(label, move |_, cx| {
                    let _ = pane.update(cx, |this, cx| this.select_tab(PrTab::Checks, cx));
                });
            }
            row
        });
        section(heading, PageList::new("pr-status", "Status").rows(rows))
    }

    fn timeline_entry(&self, entry: &Entry, now: i64, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let id = entry.id();
        let review = match entry {
            Entry::Review(review) => review_label(&review.state),
            Entry::Comment(_) => None,
        };
        let url = entry.url().map(str::to_string);
        let body = (!entry.body().trim().is_empty())
            .then(|| self.docs.get(&id))
            .flatten()
            .map(|doc| doc.render(cx));
        h_flex()
            .id(ElementId::Name(format!("pr-entry-{id}").into()))
            .items_start()
            .gap_2()
            .py_2()
            .child(div().mt_1().child(Avatar::new(entry.author()).large()))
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
                            .child(entry.author().unwrap_or("Deleted user").to_string())
                            .when_some(review, |el, (label, tone)| {
                                el.child(Label::new(label).color(review_color(tone)))
                            })
                            .child(
                                div()
                                    .id(ElementId::Name(format!("pr-entry-time-{id}").into()))
                                    .text_color(c.text.muted)
                                    .tooltip(Tooltip::text(date_time(Some(entry.at()))))
                                    .child(relative_age(Some(entry.at()), now)),
                            )
                            .child(div().flex_1())
                            .when_some(url, |el, url| {
                                el.child(
                                    IconButton::new(
                                        ElementId::Name(format!("pr-entry-open-{id}").into()),
                                        IconName::ExternalLink,
                                        "Open on GitHub",
                                    )
                                    .on_click(
                                        move |_, _, cx| crate::markdown::links::open_web(&url, cx),
                                    ),
                                )
                            }),
                    )
                    .children(
                        body.map(|body| div().px_3().py_2().text_role(TextRole::Body).child(body)),
                    ),
            )
            .into_any_element()
    }

    /// Follows the project's conversations; repaints only when what the
    /// sidebar shows of them changed.
    pub(super) fn sync_linked(&mut self, cx: &mut Context<Self>) {
        let key = self
            .core
            .data
            .as_ref()
            .and_then(|core| resource_key(&core.url));
        let hub = self.hub.read(cx);
        let open = hub.tabs(cx).conversations_of(&self.project);
        let linked = key.map_or_else(Vec::new, |key| {
            model::linked(hub.conversations(&self.project, cx), &key)
                .into_iter()
                .map(|(conversation, reference)| Linked {
                    indicator: hub.indicator(conversation, cx),
                    open: open.contains(&conversation.id),
                    conversation: Rc::new(conversation.clone()),
                    reference: reference.clone(),
                })
                .collect()
        });
        if assign(&mut self.linked, linked) {
            cx.notify();
        }
    }

    /// The sections under the Status card; empty ones are left out.
    fn details(&self, details: &Details, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut sections = Vec::new();
        if !details.people.is_empty() {
            sections.push(section(
                GroupLabel::new("Reviewers").flush(),
                PageList::new("pr-reviewers", "Reviewers")
                    .rows(details.people.iter().map(reviewer_row)),
            ));
        }
        if !details.labels.is_empty() {
            sections.push(section(
                GroupLabel::new("Labels").flush(),
                h_flex()
                    .flex_wrap()
                    .gap_1p5()
                    .children(details.labels.iter().map(label_chip)),
            ));
        }
        if !self.linked.is_empty() {
            sections.push(self.linked_list(cx));
        }
        sections
    }

    /// The details as one line that opens them.
    fn collapsed_details(&self, details: &Details, cx: &mut Context<Self>) -> Option<AnyElement> {
        let summary = details.summary()?;
        let open = self.details_open;
        Some(
            v_flex()
                .gap_3()
                .child(
                    h_flex().child(
                        ButtonLike::new("pr-details-toggle", format!("Details: {summary}"))
                            .muted()
                            .expanded(open)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.details_open = !this.details_open;
                                cx.notify();
                            }))
                            .child(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(IconSize::Small)
                                .color(TextColor::Muted),
                            )
                            .child(summary),
                    ),
                )
                .when(open, |el| el.children(self.details(details, cx)))
                .into_any_element(),
        )
    }

    fn linked_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let linked = &self.linked;
        let shown = if self.linked_all {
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
                let (hub, id) = (self.hub.clone(), conversation.id.clone());
                let relationship = match item.reference.relationship {
                    Relationship::Created => "Created",
                    Relationship::Referenced => "Referenced",
                };
                let tooltip = tooltip_lines(conversation, item.indicator);
                div()
                    .id(SharedString::from(format!("pr-linked-{id}")))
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
        v_flex()
            .gap_1p5()
            .child(GroupLabel::new("Nerve conversations").flush())
            .child(PageList::new("pr-linked", "Nerve conversations").rows(rows))
            .when(linked.len() > VISIBLE_LINKED, |el| {
                el.child(
                    h_flex().child(
                        Button::new(
                            "pr-linked-more",
                            if self.linked_all {
                                "Show fewer".to_string()
                            } else {
                                format!("Show {} more", linked.len() - VISIBLE_LINKED)
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.linked_all = !this.linked_all;
                            cx.notify();
                        })),
                    ),
                )
            })
            .into_any_element()
    }
}

/// A caption above its content.
fn section(heading: GroupLabel, content: impl IntoElement) -> AnyElement {
    v_flex()
        .gap_1p5()
        .child(heading)
        .child(content)
        .into_any_element()
}

fn chevron() -> Icon {
    Icon::new(IconName::ChevronRight)
        .size(IconSize::Small)
        .color(TextColor::Muted)
}

fn reviewer_row(reviewer: &Reviewer) -> DetailRow {
    let (icon, tone) = match reviewer.state {
        ReviewerState::Approved => (IconName::Check, TextColor::from(Tone::Success)),
        ReviewerState::Changes => (IconName::TriangleAlert, Tone::Warning.into()),
        ReviewerState::Requested => (IconName::Clock, TextColor::Muted),
        ReviewerState::Commented => (IconName::MessageSquare, TextColor::Muted),
    };
    DetailRow::new(
        format!("pr-reviewer-{}", reviewer.login),
        reviewer.login.clone(),
    )
    .truncate()
    .leading(Avatar::new(Some(&reviewer.login)))
    .trailing(
        h_flex()
            .gap_1()
            .child(Icon::new(icon).size(IconSize::Small).color(tone))
            .child(Label::new(reviewer.state.label()).color(tone)),
    )
}

/// A label with its GitHub colour as a dot.
fn label_chip(label: &GithubPrOverviewLabelsItem) -> AnyElement {
    let dot = label
        .color
        .as_deref()
        .filter(|c| c.len() == 6)
        .and_then(|c| u32::from_str_radix(c, 16).ok())
        .map(|c| gpui::Hsla::from(gpui::rgb(c)));
    Badge::new(label.name.clone())
        .map(|badge| match dot {
            Some(color) => badge.dot(color),
            None => badge,
        })
        .into_any_element()
}

/// What the sidebar lists under the Status card.
struct Details {
    people: Vec<Reviewer>,
    labels: Vec<GithubPrOverviewLabelsItem>,
    linked: usize,
}

impl Details {
    /// "2 reviewers · 1 label · 1 conversation"; `None` without any.
    fn summary(&self) -> Option<String> {
        let parts: Vec<String> = [
            (self.people.len(), "reviewer"),
            (self.labels.len(), "label"),
            (self.linked, "conversation"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, noun)| format!("{count} {noun}{}", if count == 1 { "" } else { "s" }))
        .collect();
        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
    }
}

/// A conversation that created or mentioned the PR.
#[derive(PartialEq)]
pub(super) struct Linked {
    conversation: Rc<ConversationSummary>,
    reference: Reference,
    indicator: Indicator,
    /// It has a tab.
    open: bool,
}
