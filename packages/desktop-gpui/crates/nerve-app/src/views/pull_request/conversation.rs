//! The Conversation tab: description, activity timeline, and the details
//! (reviewers, labels, linked conversations). A port of
//! `PrConversationTab.svelte` and `PrDetails.svelte`, with the details
//! always in the collapsible form the web uses at narrow widths.

use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{
    ConversationSummaryReferencesItemRelationship as Relationship, GithubPrCore,
};
use nerve_ui::components::{Button, ButtonStyle, IconButton, ScrollbarExt};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::{PrTab, PullRequestPane, avatar};
use crate::github::detail::{
    Entry, Reviewer, ReviewerState, Tone as ReviewTone, date_time, relative_age, resource_key,
    review_label, reviewers, timeline,
};
use crate::relative_time::now_ms;

const VISIBLE_LINKED: usize = 3;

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
        let c = cx.theme().colors.clone();
        let people = reviewers(
            Some(&conversation),
            self.overview.data.as_ref(),
            core.author.as_deref(),
        );
        let labels = self
            .overview
            .data
            .as_ref()
            .map(|o| o.labels.clone())
            .unwrap_or_default();
        let linked = self.linked_conversations(&core, cx);
        let has_details = !people.is_empty() || !labels.is_empty() || !linked.is_empty();
        let now = now_ms();
        let entries = timeline(&conversation);

        let description = match self.docs.get("body") {
            Some(_) if !conversation.body.trim().is_empty() => div()
                .text_role(TextRole::Body)
                .child(self.docs["body"].render(cx)),
            _ => div()
                .text_color(c.text.muted)
                .child("No description provided."),
        };

        let activity = if entries.is_empty() {
            div()
                .text_color(c.text.muted)
                .child("No comments yet.")
                .into_any_element()
        } else {
            v_flex()
                .children(
                    entries
                        .iter()
                        .map(|entry| self.timeline_entry(entry, now, cx)),
                )
                .into_any_element()
        };

        v_flex()
            .max_w(rems(52.))
            .px_4()
            .pt_2()
            .pb_10()
            .when(has_details, |el| {
                el.child(self.details(&people, &labels, &linked, cx))
            })
            .child(
                v_flex()
                    .py_4()
                    .child(
                        h_flex()
                            .gap_2()
                            .mb_3()
                            .text_color(c.text.muted)
                            .child(avatar(core.author.as_deref(), true, cx))
                            .child(
                                div().text_color(c.text.default).child(
                                    core.author
                                        .clone()
                                        .unwrap_or_else(|| "Unknown author".into()),
                                ),
                            )
                            .child(format!(
                                "opened {}",
                                relative_age(Some(&core.created_at), now)
                            )),
                    )
                    .child(description)
                    .child(
                        v_flex()
                            .mt_8()
                            .gap_4()
                            .child(div().text_color(c.text.muted).child("Activity"))
                            .child(activity),
                    ),
            )
            .into_any_element()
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
            .child(div().mt_1().child(avatar(entry.author(), true, cx)))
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
                                    .on_click(move |_, _, cx| cx.open_url(&url)),
                                )
                            }),
                    )
                    .children(
                        body.map(|body| div().px_3().py_2().text_role(TextRole::Body).child(body)),
                    ),
            )
            .into_any_element()
    }

    /// Conversations that created or referenced this PR, creators first.
    fn linked_conversations(&self, core: &GithubPrCore, cx: &Context<Self>) -> Vec<Linked> {
        let Some(key) = resource_key(&core.url) else {
            return Vec::new();
        };
        let store = self.store.read(cx);
        let mut linked: Vec<(Linked, String)> = store
            .conversations
            .get(&self.project)
            .into_iter()
            .flatten()
            .filter_map(|conversation| {
                let matches: Vec<_> = conversation
                    .references
                    .iter()
                    .filter(|r| r.resource_key == key)
                    .collect();
                if matches.is_empty() {
                    return None;
                }
                let created = matches
                    .iter()
                    .any(|r| r.relationship == Relationship::Created);
                Some((
                    Linked {
                        id: conversation.id.clone(),
                        title: conversation.title.clone(),
                        created,
                    },
                    conversation
                        .last_user_message_at
                        .clone()
                        .unwrap_or_else(|| conversation.created_at.clone()),
                ))
            })
            .collect();
        linked
            .sort_by(|(a, a_at), (b, b_at)| b.created.cmp(&a.created).then_with(|| b_at.cmp(a_at)));
        linked.into_iter().map(|(l, _)| l).collect()
    }

    fn details(
        &self,
        people: &[Reviewer],
        labels: &[nerve_client::contracts::GithubPrOverviewLabelsItem],
        linked: &[Linked],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let open = self.details_open;
        let section = |title: &'static str| div().text_color(c.text.muted).pb_1p5().child(title);
        let boxed = || {
            v_flex()
                .rounded(radius::MD)
                .border_1()
                .border_color(c.border.variant)
                .bg(c.surface.card)
                .overflow_hidden()
        };
        let body = open.then(|| {
            v_flex()
                .gap_5()
                .py_3()
                .when(!people.is_empty(), |el| {
                    el.child(v_flex().child(section("Reviewers")).child(boxed().children(
                        people.iter().enumerate().map(|(ix, reviewer)| {
                            let (icon, tone) = match reviewer.state {
                                ReviewerState::Approved => {
                                    (IconName::Check, TextColor::from(Tone::Success))
                                }
                                ReviewerState::Changes => {
                                    (IconName::TriangleAlert, Tone::Warning.into())
                                }
                                ReviewerState::Requested => (IconName::Clock, TextColor::Muted),
                                ReviewerState::Commented => {
                                    (IconName::MessageSquare, TextColor::Muted)
                                }
                            };
                            h_flex()
                                .gap_2()
                                .px_3()
                                .py_1p5()
                                .when(ix > 0, |el| el.border_t_1().border_color(c.border.variant))
                                .child(avatar(Some(&reviewer.login), false, cx))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(reviewer.login.clone()),
                                )
                                .child(
                                    h_flex()
                                        .flex_none()
                                        .gap_1()
                                        .child(Icon::new(icon).size(IconSize::Small).color(tone))
                                        .child(Label::new(reviewer.state.label()).color(tone)),
                                )
                        }),
                    )))
                })
                .when(!labels.is_empty(), |el| {
                    el.child(
                        v_flex().child(section("Labels")).child(
                            boxed()
                                .flex_row()
                                .flex_wrap()
                                .gap_1p5()
                                .px_3()
                                .py_2()
                                .children(labels.iter().map(|label| {
                                    let dot = label
                                        .color
                                        .as_deref()
                                        .filter(|c| c.len() == 6)
                                        .and_then(|c| u32::from_str_radix(c, 16).ok())
                                        .map(|c| gpui::Hsla::from(gpui::rgb(c)));
                                    h_flex()
                                        .gap_1()
                                        .h(ControlSize::Compact.height())
                                        .px_1p5()
                                        .rounded(radius::MD)
                                        .bg(c.element.background)
                                        .text_role(TextRole::Caption)
                                        .text_color(c.text.muted)
                                        .when_some(dot, |el, color| {
                                            el.child(div().size(rems(0.5)).rounded_full().bg(color))
                                        })
                                        .child(label.name.clone())
                                })),
                        ),
                    )
                })
                .when(!linked.is_empty(), |el| {
                    el.child(self.linked_list(linked, cx))
                })
        });
        v_flex()
            .border_b_1()
            .border_color(c.border.variant)
            .child(
                h_flex()
                    .id("pr-details-toggle")
                    .gap_1p5()
                    .py_2()
                    .cursor_pointer()
                    .text_role(TextRole::Ui)
                    .text_color(c.text.muted)
                    .hover(move |s| s.text_color(c.text.default))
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
                        .size(IconSize::Small),
                    )
                    .child("Details"),
            )
            .children(body)
            .into_any_element()
    }

    fn linked_list(&self, linked: &[Linked], cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let shown = if self.linked_all {
            linked.len()
        } else {
            linked.len().min(VISIBLE_LINKED)
        };
        v_flex()
            .child(
                div()
                    .text_color(c.text.muted)
                    .pb_1p5()
                    .child("Conversations"),
            )
            .child(
                v_flex()
                    .rounded(radius::MD)
                    .border_1()
                    .border_color(c.border.variant)
                    .bg(c.surface.card)
                    .overflow_hidden()
                    .children(linked.iter().take(shown).enumerate().map(|(ix, item)| {
                        let (store, id) = (self.store.clone(), item.id.clone());
                        h_flex()
                            .id(ElementId::Name(format!("pr-linked-{}", item.id).into()))
                            .gap_2()
                            .px_3()
                            .py_1p5()
                            .cursor_pointer()
                            .hover(|s| s.bg(c.ghost.hover))
                            .when(ix > 0, |el| el.border_t_1().border_color(c.border.variant))
                            .on_click(move |_, _, cx| {
                                store.update(cx, |s, cx| s.open_conversation(id.clone(), cx))
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(item.title.clone()),
                            )
                            .when(item.created, |el| {
                                el.child(Label::new("created").color(TextColor::Muted))
                            })
                    })),
            )
            .when(linked.len() > VISIBLE_LINKED, |el| {
                el.child(
                    Button::new(
                        "pr-linked-more",
                        if self.linked_all {
                            "Show fewer".to_string()
                        } else {
                            format!("Show {} more", linked.len() - VISIBLE_LINKED)
                        },
                    )
                    .style(ButtonStyle::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.linked_all = !this.linked_all;
                        cx.notify();
                    })),
                )
            })
            .into_any_element()
    }
}

/// A conversation that created or referenced the PR.
pub(super) struct Linked {
    id: String,
    title: String,
    created: bool,
}
