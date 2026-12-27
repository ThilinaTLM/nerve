//! The tab's header: the title with its number, then the state, author and
//! branches beside the actions (check out, merge, ready for review). A port of `PrHeader.svelte` and
//! `PrActions.svelte`.

use gpui::{
    AnyElement, App, Context, HighlightStyle, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, StyledText, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{GithubPr, GithubPrCore};
use nerve_ui::components::{
    Avatar, Badge, Button, ButtonStyle, Confirm, ConfirmDialog, CopyButton, IconButton, MenuEntry,
    SplitButton,
};
use nerve_ui::prelude::*;

use super::PullRequestPane;
use crate::git_ui::pr_card::state_glyph;
use crate::git_ui::pr_merge_dialog::PrMergeDialog;
use crate::github::detail::{date_time, relative_age};
use crate::github::merge::{
    Availability, Method, allowed_methods, availability, default_method, readiness,
};
use crate::relative_time::now_ms;

impl PullRequestPane {
    pub(super) fn header(
        &mut self,
        core: Option<&GithubPrCore>,
        summary: Option<&GithubPr>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let number = self.tab.number;
        let (title, state, is_draft, author, head, base) = match (core, summary) {
            (Some(core), _) => (
                Some(core.title.clone()),
                core.state.clone(),
                core.is_draft,
                core.author.clone(),
                Some(core.head_ref_name.clone()),
                Some(core.base_ref_name.clone()),
            ),
            (None, Some(pr)) => (
                Some(pr.title.clone()),
                pr.state.clone(),
                pr.is_draft,
                pr.author.clone(),
                Some(pr.head_ref_name.clone()),
                Some(pr.base_ref_name.clone()),
            ),
            (None, None) => (None, "OPEN".into(), false, None, None, None),
        };
        let known = title.is_some();
        let (icon, tone, label) = state_glyph(&state, is_draft);
        let url = self.url(cx);
        let checked_out = head.as_ref().is_some_and(|head| {
            self.model
                .read(cx)
                .checkout_of(&self.tab.repo, head, cx)
                .is_some()
        });
        let (copy_url, open_url) = (url.clone(), url.clone());
        let created = core.map(|c| c.created_at.clone());
        // One run of text, so that the number wraps with the title.
        let mut heading = title.unwrap_or_else(|| "Loading pull request".into());
        let number_at = heading.len();
        heading.push_str(&format!(" #{number}"));
        let number_style = HighlightStyle {
            color: Some(c.text.muted),
            ..Default::default()
        };
        let title_row = h_flex()
            .items_start()
            .gap_2()
            .child(
                div()
                    .id("pr-title")
                    .role(gpui::Role::Heading)
                    .aria_label(heading.clone())
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Heading)
                    .text_color(c.text.default)
                    .child(
                        StyledText::new(heading.clone())
                            .with_highlights([(number_at..heading.len(), number_style)]),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .child(
                        CopyButton::new("pr-copy-link", copy_url.unwrap_or_default())
                            .label("Copy link")
                            .icon(IconName::Link),
                    )
                    .child(
                        IconButton::new(
                            "pr-open-browser",
                            IconName::ExternalLink,
                            "Open in browser",
                        )
                        .on_click(move |_, _, cx| {
                            if let Some(url) = &open_url {
                                crate::markdown::links::open_web(url, cx);
                            }
                        }),
                    )
                    .child(
                        IconButton::new("pr-refresh", IconName::RefreshCw, "Refresh")
                            .disabled(self.refreshing)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    ),
            );
        let meta = h_flex()
            .flex_1()
            // Below this the actions wrap onto their own line.
            .min_w(rems(22.))
            .gap_1p5()
            .text_role(TextRole::Ui)
            .text_color(c.text.muted)
            .when(known, |el| {
                el.child(Badge::new(label).icon(icon).tone(tone))
            })
            .when_some(author, |el, author| {
                el.child(Avatar::new(Some(&author)))
                    .child(div().flex_none().child(author))
                    .child("\u{b7}")
            })
            .when_some(created, |el, created| {
                el.child(
                    div()
                        .id("pr-created")
                        .flex_none()
                        .whitespace_nowrap()
                        .tooltip(Tooltip::text(date_time(Some(&created))))
                        .child(relative_age(Some(&created), now_ms())),
                )
                .child("\u{b7}")
            })
            .when_some(head.zip(base), |el, (head, base)| {
                el.child(
                    div()
                        .id("pr-head")
                        .min_w_0()
                        .truncate()
                        .font_mono()
                        .tooltip(Tooltip::text(head.clone()))
                        .child(head),
                )
                .child(Icon::new(IconName::ArrowRight).size(IconSize::XSmall))
                .child(div().flex_none().font_mono().child(base))
            })
            .when(checked_out, |el| {
                el.child(
                    div()
                        .id("pr-checked-out")
                        .tooltip(Tooltip::text("Checked out in this workspace"))
                        .child(Icon::new(IconName::MonitorCheck).size(IconSize::Small)),
                )
            });
        v_flex()
            .flex_none()
            .gap_1p5()
            .px_4()
            .pt_3()
            .pb_2()
            .border_b_1()
            .border_color(c.border.variant)
            .child(title_row)
            .child(
                h_flex()
                    .flex_wrap()
                    .min_h(ControlSize::Medium.height())
                    .gap_x_3()
                    .gap_y_2()
                    .child(meta)
                    .when_some(core, |el, core| el.child(self.actions(core, cx))),
            )
            .into_any_element()
    }

    /// Check out, merge and ready for review.
    fn actions(&mut self, core: &GithubPrCore, cx: &mut Context<Self>) -> AnyElement {
        let repo = self.tab.repo.clone();
        let number = self.tab.number;
        let checkout = self
            .model
            .read(cx)
            .checkout_of(&repo, &core.head_ref_name, cx)
            .map(|(kind, _)| kind);
        let merging = self.model.read(cx).is_merging(&repo, number);
        let open = core.state == "OPEN";
        let overview = self.overview.data.clone();
        let checks = self.checks_data(cx);
        let available = match (&overview, &checks) {
            (Some(overview), Some(checks)) => {
                availability(&readiness(core, overview, checks.status))
            }
            _ => Availability::Waiting {
                reason: "Checking merge status".into(),
                bypassable: false,
            },
        };
        let allowed = overview.as_ref().map(allowed_methods).unwrap_or_default();
        let method = self
            .method
            .filter(|m| allowed.contains(m))
            .or_else(|| default_method(&allowed));
        let can_bypass = !available.is_ready() && available.bypassable() && method.is_some();
        let model = self.model.clone();
        let pane = cx.entity().downgrade();

        let checkout_button = (open && checkout.is_none()).then(|| {
            let (model, repo) = (model.clone(), repo.clone());
            let head = core.head_ref_name.clone();
            Button::new("pr-checkout", "Check out")
                .style(ButtonStyle::Outlined)
                .on_click(move |_, window, cx| {
                    let (model, repo) = (model.clone(), repo.clone());
                    ConfirmDialog::open(
                        Confirm {
                            title: format!("Check out PR #{number}?").into(),
                            description: Some(
                                format!(
                                    "This switches the repository to {head}. Uncommitted changes stay in the working tree."
                                )
                                .into(),
                            ),
                            confirm_label: "Check out branch".into(),
                            destructive: false,
                        },
                        move |_, cx| model.update(cx, |m, cx| m.checkout(&repo, number, cx)),
                        window,
                        cx,
                    );
                })
        });

        let merge_button = (open && !core.is_draft).then(|| {
            let style = match &available {
                Availability::Ready => ButtonStyle::Tinted(Tone::Success),
                Availability::Blocked { .. } => ButtonStyle::Destructive,
                Availability::Waiting { .. } => ButtonStyle::Outlined,
            };
            let disabled = merging || !available.is_ready() || method.is_none();
            let confirm = {
                let (core, model, repo) = (core.clone(), model.clone(), repo.clone());
                let blockers = available.reason().map(str::to_string);
                move |bypass: bool, method: Option<Method>, window: &mut Window, cx: &mut App| {
                    let Some(method) = method else { return };
                    let bypass_reason = bypass.then(|| blockers.clone()).flatten();
                    let (model, repo, merge_core) = (model.clone(), repo.clone(), core.clone());
                    PrMergeDialog::open(
                        &core,
                        Some(method),
                        bypass_reason.as_deref(),
                        checkout,
                        move |follow_up, _, cx| {
                            model.update(cx, |m, cx| {
                                m.merge(&repo, merge_core.clone(), method, follow_up, cx)
                            })
                        },
                        window,
                        cx,
                    );
                }
            };
            let mut entries: Vec<MenuEntry> = allowed
                .iter()
                .map(|&option| {
                    let pane = pane.clone();
                    MenuEntry::item(option.label(), move |_, cx| {
                        let _ = pane.update(cx, |this, cx| {
                            this.method = Some(option);
                            cx.notify();
                        });
                    })
                    .radio(Some(option) == method)
                })
                .collect();
            if can_bypass {
                let confirm = confirm.clone();
                entries.push(MenuEntry::Separator);
                entries.push(
                    MenuEntry::item(
                        "Merge without waiting for requirements",
                        move |window, cx| confirm(true, method, window, cx),
                    )
                    .icon(IconName::ShieldAlert)
                    .destructive(),
                );
            }
            let label = if merging {
                "Merging\u{2026}".to_string()
            } else {
                method.map_or("Merge", Method::label).to_string()
            };
            let reason = available.reason().map(|r| {
                if can_bypass {
                    format!("{r} \u{b7} You can bypass these requirements from the merge menu")
                } else {
                    r.to_string()
                }
            });
            let button = SplitButton::new("pr-merge", "Merge", "Choose merge method")
                .style(style)
                .disabled(disabled)
                .menu(if merging || (!available.is_ready() && !can_bypass) {
                    Vec::new()
                } else {
                    entries
                })
                .on_click(move |_, window, cx| confirm(false, method, window, cx))
                .child(Icon::new(IconName::GitMerge).size(IconSize::Small))
                .child(label);
            div()
                .id("pr-merge-status")
                .when_some(reason, |el, reason| el.tooltip(Tooltip::text(reason)))
                .child(button)
        });

        let ready_button = (open && core.is_draft).then(|| {
            let url = core.url.clone();
            Button::new("pr-ready", "Ready for review")
                .style(ButtonStyle::Solid)
                .on_click(move |_, _, cx| crate::markdown::links::open_web(&url, cx))
        });
        h_flex()
            .gap_1p5()
            .children(checkout_button)
            .children(merge_button)
            .children(ready_button)
            .into_any_element()
    }
}
