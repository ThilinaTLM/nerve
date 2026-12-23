//! `PrCard`: one pull request as a card, shared by the Pull Requests panel
//! and the Git panel's branch section. A port of the web's
//! `GitPullRequestRow.svelte`: state icon, number, author and age, a
//! checked-out marker, copy-link and open-on-GitHub buttons, the title, a
//! checks chip that lists the runs on hover and expands to them on click, the comment count and the
//! line counts. A click opens it, a right click asks for its menu, and
//! dragging it onto the composer mentions it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, ElementId, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Point, Render, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{GithubChecksSummary, GithubChecksSummaryStatus, GithubPr};
use nerve_ui::components::IconButton;
use nerve_ui::prelude::*;
use nerve_ui::style::{FONT_SANS, radius};
use nerve_ui::{IconSize, Spinner};

use crate::github::checks::{self, Group};
use crate::relative_time::{RelativeStyle, now_ms, relative_time_label};

type Handler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
type MenuHandler = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App) + 'static>;

/// A pull request being dragged: the composer mentions its URL.
#[derive(Clone)]
pub struct DraggedPullRequest {
    pub url: String,
}

struct DragPreview {
    label: SharedString,
}

impl Render for DragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        h_flex()
            .gap_1p5()
            .px_2()
            .h(ControlSize::Medium.height())
            .max_w(rems(20.))
            .elevation(Elevation::Elevated, cx)
            .text_role(TextRole::Ui)
            .text_color(cx.theme().colors.text.default)
            .font_family(FONT_SANS)
            .child(
                Icon::new(IconName::GitPullRequest)
                    .size(IconSize::Small)
                    .color(TextColor::Muted),
            )
            .child(div().min_w_0().truncate().child(self.label.clone()))
    }
}

/// The glyph, tone and label of a PR's state.
pub fn state_glyph(state: &str, is_draft: bool) -> (IconName, Tone, &'static str) {
    if is_draft {
        (IconName::GitPullRequestDraft, Tone::Neutral, "Draft")
    } else {
        match state {
            "MERGED" => (IconName::GitMerge, Tone::Info, "Merged"),
            "CLOSED" => (IconName::GitPullRequestClosed, Tone::Destructive, "Closed"),
            _ => (IconName::GitPullRequest, Tone::Success, "Open"),
        }
    }
}

/// The checks chip's tone.
pub fn checks_tone(checks: &GithubChecksSummary) -> Tone {
    match checks.status {
        GithubChecksSummaryStatus::Passing => Tone::Success,
        GithubChecksSummaryStatus::Failing => Tone::Destructive,
        GithubChecksSummaryStatus::Pending => Tone::Warning,
        GithubChecksSummaryStatus::None => Tone::Neutral,
    }
}

/// The glyph of a check run: only one that is running spins.
fn run_glyph(group: Group) -> AnyElement {
    let (icon, color) = match group {
        Group::Running => {
            return Spinner::new()
                .size(IconSize::XSmall)
                .color(Tone::Warning)
                .into_any_element();
        }
        Group::Queued => (IconName::Clock, TextColor::Muted),
        Group::Failed => (IconName::X, Tone::Destructive.into()),
        Group::Passed => (IconName::Check, Tone::Success.into()),
        Group::Skipped => (IconName::CircleMinus, TextColor::Muted),
    };
    Icon::new(icon)
        .size(IconSize::XSmall)
        .color(color)
        .into_any_element()
}

/// The most runs the checks tooltip lists; failing and running ones come
/// first, so what is left out has most likely passed.
const TOOLTIP_RUNS: usize = 24;

/// The checks chip's hover card: the counts, then each run and its status.
struct ChecksTooltip {
    checks: GithubChecksSummary,
}

impl Render for ChecksTooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let runs = checks::by_group(&self.checks.runs);
        let more = runs.len().saturating_sub(TOOLTIP_RUNS);
        Tooltip::surface(cx)
            .px_2()
            .py_1p5()
            .gap_1()
            .text_role(TextRole::Caption)
            .text_color(c.text.default)
            .child(
                div()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(checks::breakdown(&self.checks)),
            )
            .children(runs.into_iter().take(TOOLTIP_RUNS).map(|(group, run)| {
                h_flex()
                    .min_w_0()
                    .gap_1p5()
                    .child(div().flex_none().child(run_glyph(group)))
                    .child(div().min_w_0().truncate().child(run.name.clone()))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex_none()
                            .pl_2()
                            .text_color(c.text.muted)
                            .child(group.label()),
                    )
            }))
            .when(more > 0, |el| {
                el.child(div().text_color(c.text.muted).child(format!("{more} more")))
            })
    }
}

#[derive(IntoElement)]
pub struct PrCard {
    id: SharedString,
    pr: GithubPr,
    expanded: bool,
    checked_out: bool,
    on_open: Option<Handler>,
    on_toggle_checks: Option<Handler>,
    on_menu: Option<MenuHandler>,
}

impl PrCard {
    /// `id` must be unique among the cards shown (the panel uses the
    /// repository and number).
    pub fn new(id: impl Into<SharedString>, pr: GithubPr) -> Self {
        Self {
            id: id.into(),
            pr,
            expanded: false,
            checked_out: false,
            on_open: None,
            on_toggle_checks: None,
            on_menu: None,
        }
    }

    /// The per-run check list is shown.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// The head branch is checked out in a local worktree.
    pub fn checked_out(mut self, checked_out: bool) -> Self {
        self.checked_out = checked_out;
        self
    }

    pub fn on_open(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(handler));
        self
    }

    pub fn on_toggle_checks(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle_checks = Some(Rc::new(handler));
        self
    }

    /// A right click, with the pointer position.
    pub fn on_menu(
        mut self,
        handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for PrCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let pr = self.pr;
        let id = self.id;
        let (state_icon, state_tone, state_label) = state_glyph(&pr.state, pr.is_draft);
        let age = relative_time_label(Some(&pr.updated_at), RelativeStyle::Compact, now_ms());
        let author = pr.author.clone().unwrap_or_else(|| "unknown".into());
        let meta = if age.is_empty() {
            author
        } else {
            format!("{author} \u{b7} {age}")
        };
        let has_details = !pr.checks.runs.is_empty();
        let expanded = self.expanded && has_details;
        let copy_url = pr.url.clone();
        let open_url = pr.url.clone();
        let drag = DraggedPullRequest {
            url: pr.url.clone(),
        };
        let drag_label = SharedString::from(format!("#{} {}", pr.number, pr.title));
        // The card is a raised surface; hover steps over it like the web's `bg-hover`.
        let (card_bg, hover) = (c.surface.card, c.surface.card.blend(c.ghost.hover));
        let focus = c.border.focused;
        let number = pr.number;

        let header = h_flex()
            .min_w_0()
            .gap_1p5()
            .child(
                div()
                    .id(SharedString::from(format!("{id}-state")))
                    .flex_none()
                    .role(Role::Image)
                    .aria_label(format!("{state_label} pull request"))
                    .child(
                        Icon::new(state_icon)
                            .size(IconSize::Medium)
                            .color(state_tone),
                    ),
            )
            .child(div().flex_none().font_mono().child(format!("#{number}")))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(c.text.muted)
                    .child(meta),
            )
            .when(self.checked_out, |el| {
                el.child(
                    div()
                        .id(SharedString::from(format!("{id}-out")))
                        .flex_none()
                        .role(Role::Image)
                        .aria_label("Checked out locally")
                        .child(Icon::new(IconName::CircleCheck).size(IconSize::Medium)),
                )
            })
            .child(div().flex_1())
            .child(
                h_flex()
                    .flex_none()
                    .child(
                        IconButton::new(
                            SharedString::from(format!("{id}-copy")),
                            IconName::Link,
                            format!("Copy link to PR #{number}"),
                        )
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_url.clone()));
                        }),
                    )
                    .child(
                        IconButton::new(
                            SharedString::from(format!("{id}-github")),
                            IconName::ExternalLink,
                            format!("Open PR #{number} on GitHub"),
                        )
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.open_url(&open_url);
                        }),
                    ),
            );

        let title = div()
            .text_color(c.text.default)
            .line_clamp(2)
            .child(pr.title.clone());

        let tone = checks_tone(&pr.checks);
        let colors = cx.theme().status(tone);
        let (running, queued) = checks::unfinished(&pr.checks);
        let finished = running + queued == 0;
        let chip_label = if matches!(pr.checks.status, GithubChecksSummaryStatus::None) {
            "no checks".to_string()
        } else {
            format!("{}/{}", pr.checks.passed, pr.checks.total)
        };
        let toggle = self.on_toggle_checks;
        let chip = h_flex()
            .id(SharedString::from(format!("{id}-checks")))
            .flex_none()
            .h(ControlSize::Compact.height())
            .px_1p5()
            .gap_1()
            .rounded(radius::MD)
            .bg(colors.background)
            .text_color(colors.fg)
            .text_role(TextRole::Caption)
            .whitespace_nowrap()
            .when(running > 0, |el| {
                el.child(Spinner::new().size(IconSize::XSmall).color(tone))
            })
            .when(running == 0 && queued > 0, |el| {
                el.child(
                    Icon::new(IconName::Clock)
                        .size(IconSize::XSmall)
                        .color(tone),
                )
            })
            .when(
                finished && matches!(pr.checks.status, GithubChecksSummaryStatus::Passing),
                |el| {
                    el.child(
                        Icon::new(IconName::Check)
                            .size(IconSize::XSmall)
                            .color(tone),
                    )
                },
            )
            .when(
                finished && matches!(pr.checks.status, GithubChecksSummaryStatus::Failing),
                |el| el.child(Icon::new(IconName::X).size(IconSize::XSmall).color(tone)),
            )
            .child(chip_label)
            // The expanded card already lists the runs.
            .when(has_details && !expanded, |el| {
                let checks = pr.checks.clone();
                el.tooltip(move |_, cx| {
                    let checks = checks.clone();
                    cx.new(|_| ChecksTooltip { checks }).into()
                })
            })
            .when(has_details, |el| {
                let hover_bg = colors.fg.opacity(0.15);
                let toggle = toggle.clone();
                el.role(Role::Button)
                    .aria_label(format!(
                        "{} \u{b7} {} check details",
                        checks::breakdown(&pr.checks),
                        if expanded { "Collapse" } else { "Expand" }
                    ))
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(toggle) = &toggle {
                            toggle(window, cx);
                        }
                    })
            });

        let footer = h_flex()
            .min_w_0()
            .gap_2()
            .child(chip)
            .when(pr.comment_count > 0, |el| {
                el.child(
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .text_color(c.text.muted)
                        .child(
                            Icon::new(IconName::MessageSquare)
                                .size(IconSize::XSmall)
                                .color(TextColor::Muted),
                        )
                        .child(pr.comment_count.to_string()),
                )
            })
            .child(div().flex_1())
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .font_mono()
                    .text_role(TextRole::Caption)
                    .child(
                        div()
                            .text_color(c.success.fg)
                            .child(format!("+{}", pr.additions)),
                    )
                    .child(
                        div()
                            .text_color(c.destructive.fg)
                            .child(format!("\u{2212}{}", pr.deletions)),
                    ),
            );

        let runs = expanded.then(|| {
            v_flex()
                .gap_0p5()
                .mt_0p5()
                .children(pr.checks.runs.iter().enumerate().map(|(ix, run)| {
                    h_flex()
                        .id(ElementId::Name(format!("{id}-run-{ix}").into()))
                        .min_w_0()
                        .gap_1p5()
                        .pl_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(c.text.muted)
                                .child(run.name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .w(rems(1.))
                                .flex()
                                .justify_center()
                                .child(run_glyph(checks::group(run))),
                        )
                }))
        });

        let on_open = self.on_open;
        let on_menu = self.on_menu;
        let key_open = on_open.clone();
        div()
            .id(SharedString::from(format!("{id}-card")))
            .role(Role::ListItem)
            .aria_label(format!("#{number} {}", pr.title))
            .tab_index(0)
            .v_flex()
            .min_w_0()
            .gap_1()
            .px_2p5()
            .py_2()
            .rounded(radius::MD)
            .bg(card_bg)
            .text_role(TextRole::Ui)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .focus_visible(move |s| s.border_1().border_color(focus))
            .on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space")
                    && let Some(open) = &key_open
                {
                    cx.stop_propagation();
                    open(window, cx);
                }
            })
            .on_click(move |_, window, cx| {
                if let Some(open) = &on_open {
                    open(window, cx);
                }
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                if let Some(menu) = &on_menu {
                    cx.stop_propagation();
                    menu(event.position, window, cx);
                }
            })
            .on_drag(drag, move |_, _, _, cx| {
                cx.new(|_| DragPreview {
                    label: drag_label.clone(),
                })
            })
            .child(header)
            .child(title)
            .child(footer)
            .children(runs)
    }
}
