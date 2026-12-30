//! The Conversation tab: the description and activity, beside a sidebar with
//! the Status card, reviewers, labels and the Nerve conversations that
//! mention the PR. A narrow pane has the Status card above the description
//! and the rest collapsed into one line.

use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{GithubPrConversation, GithubPrCore, GithubPrOverviewLabelsItem};
use nerve_ui::components::{Avatar, DetailRow, GroupLabel, PageList, ScrollbarExt};
use nerve_ui::prelude::*;

use super::{PrTab, PullRequestPane};
use crate::git_ui::issue_card::label_chip;
use crate::git_ui::pr_card::run_glyph;
use crate::github::detail::{
    Entry, Reviewer, ReviewerState, Tone as ReviewTone, resource_key, review_label, reviewers,
    timeline,
};
use crate::github::status::{self, Mark};
use crate::model::assign;
use crate::relative_time::now_ms;
use crate::views::github_item::{
    CommentCard, Linked, MAIN_WIDTH, SIDEBAR_WIDTH, chevron, counts_summary, details_toggle,
    linked_list, section,
};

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
                self.selectable_body(
                    div()
                        .id("pr-conversation-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&handle)
                        .child(content),
                    cx,
                ),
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

    fn description(
        &self,
        conversation: &GithubPrConversation,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.docs.get("body") {
            Some(doc) if !conversation.body.trim().is_empty() => div()
                .text_role(TextRole::Body)
                .child(self.select.body.markdown("body", doc, cx))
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
        let id = entry.id();
        let review = match entry {
            Entry::Review(review) => review_label(&review.state),
            Entry::Comment(_) => None,
        };
        let doc = (!entry.body().trim().is_empty())
            .then(|| self.docs.get(&id))
            .flatten();
        CommentCard {
            prefix: "pr",
            id,
            author: entry.author().map(str::to_string),
            at: entry.at().to_string(),
            note: review.map(|(label, tone)| (label.to_string(), review_color(tone))),
            url: entry.url().map(str::to_string),
            body: doc,
        }
        .render(&self.select.body, now, cx)
    }

    /// Follows the project's conversations; repaints only when what the
    /// sidebar shows of them changed.
    pub(super) fn sync_linked(&mut self, cx: &mut Context<Self>) {
        let key = self
            .core
            .data
            .as_ref()
            .and_then(|core| resource_key(&core.url));
        let linked = Linked::find(self.hub.read(cx), &self.project, key, cx);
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
                .child(details_toggle("pr", summary, open, {
                    let pane = cx.entity().downgrade();
                    move |_, cx| {
                        let _ = pane.update(cx, |this, cx| {
                            this.details_open = !this.details_open;
                            cx.notify();
                        });
                    }
                }))
                .when(open, |el| el.children(self.details(details, cx)))
                .into_any_element(),
        )
    }

    fn linked_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let pane = cx.entity().downgrade();
        let on_more = Box::new(move |_: &mut Window, cx: &mut App| {
            let _ = pane.update(cx, |this, cx| {
                this.linked_all = !this.linked_all;
                cx.notify();
            });
        });
        linked_list("pr", &self.linked, self.linked_all, &self.hub, on_more, cx)
    }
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

/// What the sidebar lists under the Status card.
struct Details {
    people: Vec<Reviewer>,
    labels: Vec<GithubPrOverviewLabelsItem>,
    linked: usize,
}

impl Details {
    /// "2 reviewers · 1 label · 1 conversation"; `None` without any.
    fn summary(&self) -> Option<String> {
        counts_summary(&[
            (self.people.len(), "reviewer"),
            (self.labels.len(), "label"),
            (self.linked, "conversation"),
        ])
    }
}
