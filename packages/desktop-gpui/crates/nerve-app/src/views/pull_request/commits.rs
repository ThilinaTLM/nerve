//! The Commits tab, grouped by day. A port of `PrCommitsTab.svelte`.

use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::ScrollbarExt;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::{PrTab, PullRequestPane, avatar};
use crate::github::detail::{commits_by_day, date_time, relative_age};
use crate::relative_time::now_ms;

impl PullRequestPane {
    pub(super) fn commits_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let handle = self.scroll_handle(PrTab::Commits);
        let c = cx.theme().colors.clone();
        let now = now_ms();
        let content = match (&self.commits.data, self.commits.failed) {
            (Some(response), _) => {
                let days = commits_by_day(&response.commits, now);
                if days.is_empty() {
                    div()
                        .px_4()
                        .py_4()
                        .text_color(c.text.muted)
                        .child("No commit data available.")
                        .into_any_element()
                } else {
                    v_flex()
                        .max_w(rems(48.))
                        .gap_5()
                        .px_4()
                        .py_4()
                        .children(days.into_iter().map(|(day, commits)| {
                            v_flex()
                                .child(div().mb_1p5().text_color(c.text.muted).child(day))
                                .child(
                                    v_flex()
                                        .rounded(radius::MD)
                                        .border_1()
                                        .border_color(c.border.variant)
                                        .bg(c.surface.card)
                                        .overflow_hidden()
                                        .children(commits.into_iter().enumerate().map(
                                            |(ix, commit)| {
                                                let author = commit
                                                    .author_login
                                                    .clone()
                                                    .or_else(|| commit.author_name.clone());
                                                h_flex()
                                                    .id(ElementId::Name(
                                                        format!("pr-commit-{}", commit.oid).into(),
                                                    ))
                                                    .gap_3()
                                                    .px_3()
                                                    .py_2()
                                                    .hover(|s| s.bg(c.ghost.hover))
                                                    .when(ix > 0, |el| {
                                                        el.border_t_1().border_color(c.border.variant)
                                                    })
                                                    .child(
                                                        Icon::new(IconName::GitCommit)
                                                            .size(IconSize::Large)
                                                            .color(TextColor::Muted),
                                                    )
                                                    .child(
                                                        v_flex()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .gap_0p5()
                                                            .child(
                                                                div()
                                                                    .truncate()
                                                                    .child(commit.message_headline.clone()),
                                                            )
                                                            .child(
                                                                h_flex()
                                                                    .gap_1p5()
                                                                    .text_color(c.text.muted)
                                                                    .child(avatar(author.as_deref(), false, cx))
                                                                    .child(
                                                                        author
                                                                            .clone()
                                                                            .unwrap_or_else(|| "Unknown author".into()),
                                                                    )
                                                                    .when_some(
                                                                        commit.authored_date.clone(),
                                                                        |el, date| {
                                                                            el.child("\u{b7}").child(
                                                                                div()
                                                                                    .id(ElementId::Name(
                                                                                        format!("pr-commit-time-{}", commit.oid)
                                                                                            .into(),
                                                                                    ))
                                                                                    .tooltip(Tooltip::text(date_time(Some(&date))))
                                                                                    .child(relative_age(Some(&date), now)),
                                                                            )
                                                                        },
                                                                    ),
                                                            ),
                                                    )
                                                    .when_some(
                                                        commit.additions.zip(commit.deletions),
                                                        |el, (add, del)| {
                                                            el.child(
                                                                h_flex()
                                                                    .flex_none()
                                                                    .gap_1p5()
                                                                    .child(
                                                                        div()
                                                                            .text_color(c.success.fg)
                                                                            .child(format!("+{add}")),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_color(c.destructive.fg)
                                                                            .child(format!("\u{2212}{del}")),
                                                                    ),
                                                            )
                                                        },
                                                    )
                                                    .child(Badge::new(commit.abbrev.clone()).mono(true))
                                            },
                                        )),
                                )
                        }))
                        .into_any_element()
                }
            }
            (None, true) => self.unavailable("Commits", PrTab::Commits, cx),
            (None, false) => self.skeleton("Loading commits", 6, cx),
        };
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("pr-commits-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .child(content),
            )
            .vertical_scrollbar("pr-commits-scrollbar", &handle)
            .into_any_element()
    }
}
