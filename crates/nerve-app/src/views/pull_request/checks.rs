//! The Checks tab: a summary bar and the runs grouped by state. A port of
//! `PrChecksTab.svelte`.

use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{GithubChecksSummary, GithubChecksSummaryRunsItem as Run};
use nerve_ui::components::{IconButton, ScrollbarExt};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::{PrTab, PullRequestPane};
use crate::github::checks::{GROUP_ORDER, Group, format_duration, group, run_seconds, summarize};
use crate::relative_time::now_ms;

impl PullRequestPane {
    pub(super) fn checks_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let handle = self.scroll_handle(PrTab::Checks);
        let content = match (self.checks_data(cx), self.checks.failed) {
            (Some(checks), _) => self.checks_body(&checks, cx),
            (None, true) => self.unavailable("Checks", PrTab::Checks, cx),
            (None, false) => self.skeleton("Loading checks", 6, cx),
        };
        div()
            .relative()
            .size_full()
            .child(
                self.selectable_body(
                    div()
                        .id("pr-checks-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&handle)
                        .child(content),
                    cx,
                ),
            )
            .vertical_scrollbar("pr-checks-scrollbar", &handle)
            .into_any_element()
    }

    fn checks_body(&self, checks: &GithubChecksSummary, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        if checks.runs.is_empty() {
            return div()
                .px_4()
                .py_4()
                .text_color(c.text.muted)
                .child("No checks have been reported.")
                .into_any_element();
        }
        let summary = summarize(&checks.runs);
        let select = &self.select.body;
        let now = now_ms();
        let headline_icon = if summary.count(Group::Failed) > 0 {
            Icon::new(IconName::CircleX)
                .size(IconSize::Large)
                .color(Tone::Destructive)
                .into_any_element()
        } else if summary.waiting() > 0 {
            Spinner::new()
                .size(IconSize::Large)
                .color(Tone::Warning)
                .into_any_element()
        } else {
            Icon::new(IconName::CircleCheck)
                .size(IconSize::Large)
                .color(Tone::Success)
                .into_any_element()
        };
        // Failures first so they are never hidden.
        let segments = [
            (c.destructive.fg, summary.count(Group::Failed)),
            (
                c.warning.fg,
                summary.count(Group::Running) + summary.count(Group::Queued),
            ),
            (c.success.fg, summary.count(Group::Passed)),
            (c.border.default, summary.count(Group::Skipped)),
        ];
        let bar = h_flex()
            .h(rems(0.25))
            .gap(gpui::px(1.))
            .rounded_full()
            .overflow_hidden()
            .children(segments.into_iter().filter(|(_, count)| *count > 0).map(
                |(color, count)| {
                    div()
                        .h_full()
                        .w(gpui::relative(count as f32 / summary.total as f32))
                        .bg(color)
                },
            ));
        v_flex()
            .max_w(rems(48.))
            .gap_5()
            .px_4()
            .py_4()
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex().gap_2().child(headline_icon).child(
                            div()
                                .text_role(TextRole::Heading)
                                .child(select.text("headline", summary.headline.clone())),
                        ),
                    )
                    .child(bar)
                    .child(div().text_color(c.text.muted).child(select.text(
                        "progress",
                        format!(
                            "{} of {} complete{}",
                            summary.complete,
                            summary.total,
                            if summary.required_not_passing > 0 {
                                format!(
                                    " \u{b7} {} required not passing",
                                    summary.required_not_passing
                                )
                            } else {
                                String::new()
                            }
                        ),
                    ))),
            )
            .children(GROUP_ORDER.into_iter().filter_map(|g| {
                let runs: Vec<&Run> = checks.runs.iter().filter(|r| group(r) == g).collect();
                (!runs.is_empty()).then(|| {
                    v_flex()
                        .child(
                            h_flex()
                                .gap_1p5()
                                .pb_1p5()
                                .text_color(c.text.muted)
                                .child(select.text(format!("group-{}", g.label()), g.label()))
                                .child(runs.len().to_string()),
                        )
                        .child(
                            v_flex()
                                .rounded(radius::MD)
                                .border_1()
                                .border_color(c.border.variant)
                                .bg(c.surface.card)
                                .overflow_hidden()
                                .children(
                                    runs.into_iter()
                                        .enumerate()
                                        .map(|(ix, run)| self.check_row(g, ix, run, now, cx)),
                                ),
                        )
                })
            }))
            .into_any_element()
    }

    fn check_row(
        &self,
        g: Group,
        ix: usize,
        run: &Run,
        now: i64,
        cx: &Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let glyph = match g {
            Group::Running => Spinner::new()
                .size(IconSize::Medium)
                .color(Tone::Warning)
                .into_any_element(),
            Group::Failed => Icon::new(IconName::CircleX)
                .size(IconSize::Medium)
                .color(Tone::Destructive)
                .into_any_element(),
            Group::Queued => Icon::new(IconName::Clock)
                .size(IconSize::Medium)
                .color(TextColor::Muted)
                .into_any_element(),
            Group::Passed => Icon::new(IconName::CircleCheck)
                .size(IconSize::Medium)
                .color(Tone::Success)
                .into_any_element(),
            Group::Skipped => Icon::new(IconName::CircleMinus)
                .size(IconSize::Medium)
                .color(TextColor::Muted)
                .into_any_element(),
        };
        let secondary = match (
            &run.workflow,
            run.required == Some(true) && g != Group::Passed,
        ) {
            (Some(workflow), true) => format!("{workflow}\u{a0}\u{b7} required"),
            (Some(workflow), false) => workflow.clone(),
            (None, true) => "required".into(),
            (None, false) => String::new(),
        };
        let duration = match g {
            Group::Queued => "waiting".to_string(),
            Group::Skipped => String::new(),
            _ => run_seconds(run, now)
                .map(format_duration)
                .unwrap_or_default(),
        };
        let key = format!("{}-{ix}", run.name);
        let text = |part: &str, text: String| {
            let key = format!("{part}-{}-{key}", g.label());
            self.select.body.text(key, text)
        };
        h_flex()
            .id(ElementId::Name(format!("pr-check-{key}").into()))
            .items_start()
            .gap_2p5()
            .px_3()
            .py_2()
            .hover(|s| s.bg(c.ghost.hover))
            .when(ix > 0, |el| el.border_t_1().border_color(c.border.variant))
            .child(div().h(rems(1.25)).flex().items_center().child(glyph))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap_2()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(text("name", run.name.clone())),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(c.text.muted)
                                    .child(text("workflow", secondary)),
                            ),
                    )
                    .when_some(
                        run.summary.clone().filter(|_| g == Group::Failed),
                        |el, summary| {
                            el.child(
                                div()
                                    .mt_0p5()
                                    .truncate()
                                    .font_mono()
                                    .text_color(c.text.muted)
                                    .child(text("summary", summary)),
                            )
                        },
                    ),
            )
            .child(
                div()
                    .h(rems(1.25))
                    .flex()
                    .items_center()
                    .text_color(c.text.muted)
                    .child(text("duration", duration)),
            )
            .child(match run.url.clone() {
                Some(url) => IconButton::new(
                    ElementId::Name(format!("pr-check-open-{key}").into()),
                    IconName::ExternalLink,
                    "Open details",
                )
                .on_click(move |_, _, cx| crate::markdown::links::open_web(&url, cx))
                .into_any_element(),
                None => div().size(rems(1.375)).into_any_element(),
            })
            .into_any_element()
    }
}
