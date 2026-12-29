//! `IssueCard`: one issue as an [`ItemCard`]. Its footer has the labels, the
//! pull request that will close it, the comment count and the first assignee.

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, Pixels, Point, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nerve_client::contracts::{GithubIssue, GithubPrLabel};
use nerve_ui::components::{Avatar, Badge};
use nerve_ui::prelude::*;

use super::item_card::{ItemActions, ItemCard, comment_count, footer_mark};
use super::pr_card;
use crate::relative_time::{RelativeStyle, now_ms, relative_time_label};

const LABELS: usize = 3;

/// The glyph, tone and label of an issue's state.
pub fn state_glyph(state: &str, reason: Option<&str>) -> (IconName, Tone, &'static str) {
    match (state, reason) {
        ("CLOSED", Some("NOT_PLANNED")) => (
            IconName::CircleSlash,
            Tone::Neutral,
            "Closed as not planned",
        ),
        ("CLOSED", Some("DUPLICATE")) => {
            (IconName::CircleSlash, Tone::Neutral, "Closed as duplicate")
        }
        ("CLOSED", Some("COMPLETED")) => (IconName::CircleCheck, Tone::Info, "Closed as completed"),
        ("CLOSED", _) => (IconName::CircleCheck, Tone::Info, "Closed"),
        _ => (IconName::CircleDot, Tone::Success, "Open"),
    }
}

/// A label with its GitHub colour as a dot.
pub fn label_chip(label: &GithubPrLabel) -> Badge {
    let color = label
        .color
        .as_deref()
        .filter(|c| c.len() == 6)
        .and_then(|c| u32::from_str_radix(c, 16).ok());
    let badge = Badge::new(label.name.clone());
    match color {
        Some(color) => badge.dot(gpui::rgb(color).into()),
        None => badge,
    }
}

#[derive(IntoElement)]
pub struct IssueCard {
    id: SharedString,
    issue: GithubIssue,
    narrow: bool,
    actions: ItemActions,
}

impl IssueCard {
    /// `id` must be unique among the cards shown.
    pub fn new(id: impl Into<SharedString>, issue: GithubIssue) -> Self {
        Self {
            id: id.into(),
            issue,
            narrow: false,
            actions: ItemActions::default(),
        }
    }

    /// Leaves out the number of the closing pull request.
    pub fn narrow(mut self, narrow: bool) -> Self {
        self.narrow = narrow;
        self
    }

    pub fn on_open(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.actions = self.actions.on_open(handler);
        self
    }

    /// A right click, with the pointer position.
    pub fn on_menu(
        mut self,
        handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.actions = self.actions.on_menu(handler);
        self
    }
}

impl RenderOnce for IssueCard {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let issue = self.issue;
        let id = self.id;
        let (icon, tone, state) = state_glyph(&issue.state, issue.state_reason.as_deref());
        let more = issue.labels.len().saturating_sub(LABELS);
        let pull = issue.pulls.iter().find(|pull| pull.state == "OPEN");
        let pull = pull.map(|pull| {
            let (icon, tone, state) = pr_card::state_glyph(&pull.state, pull.is_draft);
            let text = match self.narrow {
                true => String::new(),
                false => format!("#{}", pull.number),
            };
            let hint = format!("{state} pull request #{} closes this issue", pull.number);
            div()
                .id(SharedString::from(format!("{id}-pull")))
                .flex_none()
                .aria_label(hint.clone())
                .tooltip(Tooltip::text(hint))
                .child(footer_mark(icon, tone.into(), text))
        });
        let assignee = issue.assignees.first().map(|first| {
            let names: Vec<&str> = issue.assignees.iter().map(|a| a.login.as_str()).collect();
            let hint = format!("Assigned to {}", names.join(", "));
            div()
                .id(SharedString::from(format!("{id}-assignee")))
                .flex_none()
                .aria_label(hint.clone())
                .tooltip(Tooltip::text(hint))
                .child(Avatar::new(Some(&first.login)))
        });
        let marks = pull.is_some() || assignee.is_some() || issue.comment_count > 0;
        let footer = (marks || !issue.labels.is_empty()).then(|| {
            h_flex()
                .min_w_0()
                .items_end()
                .gap_2()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .gap_1()
                        .children(issue.labels.iter().take(LABELS).map(label_chip))
                        .when(more > 0, |el| el.child(Badge::new(format!("+{more}")))),
                )
                .children(pull)
                .children(comment_count(issue.comment_count))
                .children(assignee)
        });
        ItemCard {
            id,
            noun: "issue",
            icon,
            tone,
            state: format!("{state} issue").into(),
            number: issue.number,
            author: issue.author,
            age: relative_time_label(Some(&issue.updated_at), RelativeStyle::Compact, now_ms()),
            title: issue.title.into(),
            url: issue.url,
            mark: None,
            footer: footer.map(IntoElement::into_any_element),
            below: None,
            actions: self.actions,
        }
    }
}
