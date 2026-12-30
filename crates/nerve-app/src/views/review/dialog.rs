//! The one review dialog for every kind of configuration (the web's
//! `ConfigurationReviewDialog.svelte` and its host): what the item can do,
//! where its source is, and the decision on exactly this version. Several
//! items are steps of the same dialog, shown in its header; its size does not
//! change between them. It decides only on an explicit click.

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, ScrollHandle, StatefulInteractiveElement, Styled, Task, Window,
    div, point, px, rems,
};
use nerve_client::ClientError;
use nerve_client::contracts::operations::{ConfigurationDecide, ConfigurationReview};
use nerve_client::contracts::{ConfigurationReviewDetail as Detail, TrustState};
use nerve_ui::components::{DialogShell, DialogSize, ModalLayer, ModalOptions};
use nerve_ui::prelude::*;
use web_time::Instant;

use super::sections::{OpenSource, capability_list, source_block};
use crate::hub::Hub;
use crate::review::format::{change_line, kind_line};
use crate::review::queue::{Decision, Load, Outcome, Queue, refusal};
use crate::review::target::{icon, settings_page};
use crate::trust::{TrustDecisionActions, TrustStateBadge};

/// The height with several items, so nothing moves between the steps. One item
/// keeps its natural height, because there is nothing to step to.
const HEIGHT: f32 = 32.;
/// Trust stays under the pointer when the next item shows. A click this soon
/// after was meant for the previous one.
const GUARD: Duration = Duration::from_millis(350);
/// Most reads are quicker; the content dims only when one takes longer.
const SLOW: Duration = Duration::from_millis(150);

pub struct ReviewDialog {
    hub: Entity<Hub>,
    queue: Queue,
    focus: FocusHandle,
    /// The dialog is the window's open modal.
    shown: bool,
    /// A long source list shows every file.
    all_sources: bool,
    /// When the content the user decides on last changed.
    shown_at: Option<Instant>,
    /// A read or a decision takes noticeably long.
    slow: bool,
    slow_timer: Option<Task<()>>,
    body_scroll: ScrollHandle,
}

/// The daemon's own words, without the protocol's error code.
fn message(error: ClientError) -> String {
    match error {
        ClientError::Protocol { message, .. } => message,
        other => other.to_string(),
    }
}

impl ReviewDialog {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        Self {
            hub,
            queue: Queue::default(),
            focus: cx.focus_handle(),
            shown: false,
            all_sources: false,
            shown_at: None,
            slow: false,
            slow_timer: None,
            body_scroll: ScrollHandle::new(),
        }
    }

    /// Opens the dialog on `targets`, starting at `start`.
    pub fn open(
        &mut self,
        targets: Vec<nerve_client::contracts::ConfigurationReviewTarget>,
        start: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let load = self.queue.start(targets, start);
        if !self.queue.is_open() {
            return;
        }
        let this = cx.weak_entity();
        let options = ModalOptions {
            on_close: Some(std::rc::Rc::new(move |_, cx| {
                let _ = this.update(cx, |this, _| {
                    this.shown = false;
                    this.queue.close();
                });
            })),
            ..ModalOptions::default()
        };
        // Deferred: the layer reads this view for its focus handle.
        let view = cx.entity();
        window.defer(cx, move |window, cx| {
            ModalLayer::open(view, options, window, cx)
        });
        self.shown = true;
        self.follow(load, window, cx);
    }

    /// After a change to the queue: reads the next item, or closes.
    fn follow(&mut self, load: Option<Load>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(load) = load {
            self.read(load, window, cx);
        } else if !self.queue.is_open() && self.shown {
            // Deferred: closing runs `on_close`, which updates this view.
            window.defer(cx, ModalLayer::close);
        }
        cx.notify();
    }

    /// Dims the content if what was just started takes long.
    fn expect_answer(&mut self, cx: &mut Context<Self>) {
        self.slow_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW).await;
            let _ = this.update(cx, |this, cx| {
                this.slow = true;
                cx.notify();
            });
        }));
    }

    fn answered(&mut self) {
        self.slow = false;
        self.slow_timer = None;
    }

    /// The user now looks at other content.
    fn content_changed(&mut self) {
        self.shown_at = Some(Instant::now());
        self.body_scroll.set_offset(point(px(0.), px(0.)));
    }

    fn read(&mut self, load: Load, window: &mut Window, cx: &mut Context<Self>) {
        self.expect_answer(cx);
        let client = self.hub.read(cx).client();
        cx.spawn_in(window, async move |this, cx| {
            let result = client
                .request::<ConfigurationReview>(&load.target)
                .await
                .map_err(message);
            let _ = this.update(cx, |this, cx| {
                if this.queue.loaded(load.request, result) {
                    this.answered();
                    this.all_sources = false;
                    this.content_changed();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn step(
        &mut self,
        f: impl FnOnce(&mut Queue) -> Option<Load>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let load = f(&mut self.queue);
        self.follow(load, window, cx);
    }

    /// A click meant for the previous item.
    fn too_soon(&self) -> bool {
        self.shown_at.is_some_and(|at| at.elapsed() < GUARD)
    }

    fn skip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.too_soon() {
            self.step(Queue::skip, window, cx);
        }
    }

    fn decide(&mut self, trusted: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.too_soon() {
            return;
        }
        let Some(Decision { request, params }) = self.queue.decide(trusted) else {
            return;
        };
        self.expect_answer(cx);
        // The buttons are disabled while busy; keep the focus in the dialog.
        window.focus(&self.focus, cx);
        cx.notify();
        let client = self.hub.read(cx).client();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = match client.request::<ConfigurationDecide>(&params).await {
                Ok(_) => Outcome::Decided,
                Err(e) => {
                    let current = client
                        .request::<ConfigurationReview>(&params.target)
                        .await
                        .ok();
                    refusal(message(e), &params.digest, current)
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if outcome == Outcome::Decided {
                    // The bell, the island and the welcome follow.
                    let attention = this.hub.read(cx).attention.clone();
                    attention.update(cx, |attention, cx| attention.refresh(cx));
                }
                let stale = matches!(outcome, Outcome::Stale(_));
                let load = this.queue.decided(request, outcome);
                if !this.queue.busy && !this.queue.loading {
                    this.answered();
                }
                if stale {
                    this.content_changed();
                }
                this.follow(load, window, cx);
            });
        })
        .detach();
    }

    /// Leaves the dialog for the item's page in Settings.
    fn show_in_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.queue.current() else {
            return;
        };
        let page = {
            let attention = self.hub.read(cx).attention.read(cx);
            settings_page(target, |t| {
                let scope = match t.scope {
                    nerve_client::contracts::ConfigurationReviewTargetScope::User => {
                        crate::attention::entries::Scope::User
                    }
                    _ => crate::attention::entries::Scope::Project,
                };
                attention.profile_page(scope, &t.id)
            })
        };
        let Some(page) = page else {
            return;
        };
        let hub = self.hub.clone();
        // Deferred: closing runs `on_close`, which updates this view.
        window.defer(cx, move |window, cx| {
            ModalLayer::close(window, cx);
            hub.update(cx, |hub, cx| hub.open_settings(page, cx));
        });
    }

    /// The file viewer opens a file within a project; a user file opens in
    /// the open one.
    fn source_project(&self, cx: &App) -> Option<String> {
        self.queue
            .current()
            .and_then(|t| t.project_id.clone())
            .or_else(|| self.hub.read(cx).selected_project(cx).map(str::to_string))
    }

    fn open_source(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.source_project(cx) else {
            return;
        };
        let hub = self.hub.clone();
        window.defer(cx, move |window, cx| {
            ModalLayer::close(window, cx);
            hub.update(cx, |hub, cx| {
                if hub.selected_project(cx) != Some(project.as_str()) {
                    hub.select_project(project, cx);
                }
                hub.open_file(&path, None, cx);
            });
        });
    }

    fn body(&self, review: &Detail, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = cx.theme().colors.clone();
        let highlight = review.state != TrustState::Trusted;
        let openable = self.source_project(cx).is_some();
        let mut body = Vec::new();
        if let Some(change) = change_line(review, crate::relative_time::now_ms()) {
            body.push(
                h_flex()
                    .gap_1p5()
                    .text_color(c.text.muted)
                    .child(
                        Icon::new(IconName::PenLine)
                            .size(IconSize::Small)
                            .color(TextColor::Muted),
                    )
                    .child(change)
                    .into_any_element(),
            );
        }
        body.push(
            FormField::new("What it can do")
                .control(capability_list(&review.items, highlight, window, cx))
                .stacked()
                .into_any_element(),
        );
        let files = review.sources.len();
        body.push(
            FormField::new(if files > 1 {
                format!("Source · {files} files")
            } else {
                "Source".to_string()
            })
            .control(source_block(
                &review.sources,
                highlight,
                self.all_sources,
                openable.then(|| -> OpenSource {
                    let dialog = cx.weak_entity();
                    Rc::new(move |path, window, cx| {
                        let _ = dialog.update(cx, |this, cx| this.open_source(path, window, cx));
                    })
                }),
                {
                    let dialog = cx.weak_entity();
                    move |_, cx| {
                        let _ = dialog.update(cx, |this, cx| {
                            this.all_sources = !this.all_sources;
                            cx.notify();
                        });
                    }
                },
                cx,
            ))
            .stacked()
            .into_any_element(),
        );
        body.push(
            div()
                .text_color(c.text.muted)
                .child(if review.state == TrustState::Trusted {
                    "You trusted this exact version. Revoke turns it off."
                } else {
                    "Trust covers this exact version. A change outside Nerve asks again."
                })
                .into_any_element(),
        );
        body
    }
}

impl Focusable for ReviewDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ReviewDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let review = self.queue.review.clone();
        let pending = self.queue.busy || self.queue.loading;
        // A quick answer changes nothing in between, so nothing flickers. The
        // queue refuses decisions meanwhile either way.
        let dimmed = self.slow && pending;
        let title = match &review {
            Some(r) if r.state == TrustState::Trusted => format!("“{}”", r.name),
            Some(r) => format!("Trust “{}”?", r.name),
            None => "Review".to_string(),
        };
        let mut shell = DialogShell::new("configuration-review", &self.focus, title)
            .size(DialogSize::Medium)
            .scroll(&self.body_scroll)
            .close_label("Close review");
        if let Some(review) = &review {
            shell = shell
                .leading(
                    Icon::new(icon(review.target.kind))
                        .size(IconSize::Medium)
                        .color(TextColor::Muted),
                )
                // In the body: beside the steps the title would be cut.
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            TrustStateBadge::new("review-state", review.state)
                                .changed(review.changed_since_decision),
                        )
                        .child(
                            Label::new(kind_line(review))
                                .color(TextColor::Muted)
                                .truncate(),
                        ),
                );
        }
        let (index, total) = (self.queue.index, self.queue.entries.len());
        if total > 1 {
            let arrow = |id: &'static str, icon, name, to: Option<usize>| {
                IconButton::new(id, icon, name)
                    .size(ControlSize::Small)
                    .disabled(to.is_none() || dimmed)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(to) = to {
                            this.step(|queue| queue.select(to), window, cx)
                        }
                    }))
            };
            let next = Some(index + 1).filter(|ix| *ix < total);
            shell = shell.height(rems(HEIGHT)).header_action(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .mr_2()
                    .child(arrow(
                        "review-previous",
                        IconName::ChevronLeft,
                        "Previous",
                        index.checked_sub(1),
                    ))
                    // Wide enough that the digits do not move the button.
                    .child(
                        h_flex().min_w(rems(3.)).justify_center().child(
                            Label::new(format!("{} of {total}", index + 1))
                                .role(TextRole::Caption)
                                .color(TextColor::Muted),
                        ),
                    )
                    .child(arrow("review-next", IconName::ChevronRight, "Next", next)),
            );
        }
        // Launch definitions have no page.
        let has_page = self
            .queue
            .current()
            .is_some_and(|t| settings_page(t, |_| None).is_some());
        if has_page {
            shell = shell.header_action(
                IconButton::new("review-settings", IconName::Settings, "Open in Settings")
                    .size(ControlSize::Small)
                    .disabled(dimmed)
                    .on_click(cx.listener(|this, _, window, cx| this.show_in_settings(window, cx))),
            );
        }
        if let Some(notice) = &self.queue.notice {
            shell = shell.child(
                Callout::new("review-notice", Tone::Warning, notice.clone())
                    .icon(IconName::TriangleAlert),
            );
        }
        if let Some(error) = &self.queue.error {
            let mut callout = Callout::new("review-error", Tone::Destructive, error.clone());
            if review.is_none() {
                callout = callout.action(
                    Button::new("review-retry", "Retry")
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.step(Queue::reload, window, cx)),
                        ),
                );
            }
            shell = shell.child(callout);
        }
        match &review {
            Some(review) => {
                shell = shell.child(
                    v_flex()
                        .gap_2()
                        .when(dimmed, |el| el.opacity(0.5))
                        .children(self.body(review, window, cx)),
                )
            }
            None if self.queue.loading => {
                let c = cx.theme().colors.clone();
                let bar = |height: f32| {
                    div()
                        .h(rems(height))
                        .rounded(nerve_ui::style::radius::MD)
                        .bg(c.element.background)
                };
                shell = shell.child(
                    v_flex()
                        .id("review-loading")
                        .role(Role::Status)
                        .aria_label("Loading review")
                        .gap_2()
                        .child(bar(1.).w_1_2())
                        .child(bar(4.))
                        .child(bar(2.25)),
                );
            }
            None => {}
        }
        match &review {
            Some(review) => {
                let this = cx.weak_entity();
                let act = move |f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                    let this = this.clone();
                    move |window: &mut Window, cx: &mut App| {
                        let _ = this.update(cx, |this, cx| f(this, window, cx));
                    }
                };
                shell = shell.footer(div().flex_1());
                if review.state == TrustState::Trusted {
                    // Not now is only offered while there is something to decide.
                    shell = shell.footer(
                        Button::new("review-close", "Close")
                            .style(ButtonStyle::Outlined)
                            .on_click(|_, window, cx| ModalLayer::close(window, cx)),
                    );
                }
                shell = shell.footer(
                    TrustDecisionActions::new("review", review.state)
                        .size(ControlSize::Medium)
                        .busy(dimmed)
                        .on_skip(act(|this, w, cx| this.skip(w, cx)))
                        .on_trust(act(|this, w, cx| this.decide(true, w, cx)))
                        .on_decline(act(|this, w, cx| this.decide(false, w, cx)))
                        .on_revoke(act(|this, w, cx| this.decide(false, w, cx))),
                );
            }
            None => {
                let label = if self.queue.upcoming().is_some() {
                    "Not now"
                } else {
                    "Close"
                };
                shell = shell.footer(
                    Button::new("review-skip", label)
                        .style(ButtonStyle::Outlined)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.step(Queue::skip, window, cx)),
                        ),
                );
            }
        }
        shell
    }
}
