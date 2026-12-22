//! The one review dialog for every kind of configuration (the web's
//! `ConfigurationReviewDialog.svelte` and its host): what the item can do,
//! where its source is, and the decision on exactly this version. It steps
//! through a queue and decides only on an explicit click.

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    StyledText, TextRun, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::ClientError;
use nerve_client::contracts::operations::{ConfigurationDecide, ConfigurationReview};
use nerve_client::contracts::{
    ConfigurationReviewDetail as Detail, ConfigurationReviewDetailItemsItem as Item,
    ConfigurationReviewDetailSourcesItem as Source, TrustState,
};
use nerve_ui::components::{DialogShell, DialogSize, ModalLayer, ModalOptions};
use nerve_ui::prelude::*;
use nerve_ui::style::FONT_MONO;

use crate::hub::Hub;
use crate::review::format::{
    SOURCE_COLLAPSE_AFTER, SOURCE_PREVIEW, change_line, code_spans, kind_line, ordered_items,
    ordered_sources,
};
use crate::review::queue::{Decision, Load, Outcome, Queue, refusal};
use crate::review::target::{icon, settings_page};
use crate::trust::{TrustDecisionActions, TrustStateBadge};

pub struct ReviewDialog {
    hub: Entity<Hub>,
    queue: Queue,
    focus: FocusHandle,
    /// The dialog is the window's open modal.
    shown: bool,
    /// A long source list shows every file.
    all_sources: bool,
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
            self.all_sources = false;
            self.read(load, window, cx);
        } else if !self.queue.is_open() && self.shown {
            // Deferred: closing runs `on_close`, which updates this view.
            window.defer(cx, ModalLayer::close);
        }
        cx.notify();
    }

    fn read(&mut self, load: Load, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.hub.read(cx).client();
        cx.spawn_in(window, async move |this, cx| {
            let result = client
                .request::<ConfigurationReview>(&load.target)
                .await
                .map_err(message);
            let _ = this.update(cx, |this, cx| {
                this.queue.loaded(load.request, result);
                cx.notify();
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

    fn decide(&mut self, trusted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Decision { request, params }) = self.queue.decide(trusted) else {
            return;
        };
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
                let load = this.queue.decided(request, outcome);
                this.follow(load, window, cx);
            });
        })
        .detach();
    }

    fn details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn capabilities(
        &self,
        items: &[Item],
        highlight: bool,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        if items.is_empty() {
            return div()
                .text_color(c.text.muted)
                .child("Nothing to report.")
                .into_any_element();
        }
        v_flex()
            .id("review-items")
            .role(Role::List)
            .aria_label("What it can do")
            .gap_1()
            .children(
                ordered_items(items)
                    .into_iter()
                    .enumerate()
                    .map(|(ix, item)| {
                        let marker = if item.broad {
                            div()
                                .id(("review-broad", ix))
                                .role(Role::Image)
                                .aria_label("Broad")
                                .child(
                                    Icon::new(IconName::TriangleAlert)
                                        .size(IconSize::Small)
                                        .color(if highlight {
                                            TextColor::from(Tone::Warning)
                                        } else {
                                            TextColor::Muted
                                        }),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .size(rems(0.25))
                                .rounded_full()
                                .bg(c.text.muted)
                                .into_any_element()
                        };
                        h_flex()
                            .id(("review-item", ix))
                            .role(Role::ListItem)
                            .aria_label(SharedString::from(item.text.replace('`', "")))
                            .items_start()
                            .gap_2()
                            .child(
                                div()
                                    .flex_none()
                                    .w(rems(0.875))
                                    .h(rems(1.25))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(marker),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(code_text(&item.text, window, cx)),
                            )
                            .when(item.new, |el| el.child(Badge::new("New").tone(Tone::Info)))
                    }),
            )
            .into_any_element()
    }

    fn sources(
        &self,
        sources: &[Source],
        highlight: bool,
        openable: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let ordered = ordered_sources(sources);
        let total = ordered.len();
        let collapsible = total > SOURCE_COLLAPSE_AFTER;
        let take = if collapsible && !self.all_sources {
            SOURCE_PREVIEW
        } else {
            total
        };
        let mut rows: Vec<AnyElement> = ordered
            .into_iter()
            .take(take)
            .enumerate()
            .map(|(ix, source)| {
                let script = source.script == Some(true);
                let row = h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .child(
                        Icon::new(if script {
                            IconName::FileCode
                        } else {
                            IconName::FileText
                        })
                        .size(IconSize::Small)
                        .color(TextColor::Muted),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(FONT_MONO)
                            .child(source.label.clone()),
                    )
                    .when(script, |el| {
                        el.child(Badge::new("Script").tone(if highlight {
                            Tone::Warning
                        } else {
                            Tone::Neutral
                        }))
                    });
                if !openable {
                    return h_flex()
                        .h(rems(1.75))
                        .px_2p5()
                        .child(row)
                        .into_any_element();
                }
                let path = source.path.clone();
                ButtonLike::new(("review-source", ix), format!("Open {}", source.label))
                    .size(ControlSize::Large)
                    .full_width()
                    .tooltip(format!("Open {}", source.path), None)
                    .child(row)
                    .child(
                        Icon::new(IconName::ExternalLink)
                            .size(IconSize::Small)
                            .color(TextColor::Muted),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_source(path.clone(), window, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        if total == 0 {
            rows.push(
                div()
                    .px_2p5()
                    .py_1p5()
                    .text_color(c.text.muted)
                    .child("No files.")
                    .into_any_element(),
            );
        }
        if collapsible {
            let hidden = total - SOURCE_PREVIEW;
            let label = if self.all_sources {
                "Show fewer".to_string()
            } else {
                format!(
                    "Show {hidden} more {}",
                    if hidden == 1 { "file" } else { "files" }
                )
            };
            rows.push(
                ButtonLike::new("review-more-sources", SharedString::from(label.clone()))
                    .size(ControlSize::Large)
                    .full_width()
                    .expanded(self.all_sources)
                    .child(div().flex_1().text_color(c.text.muted).child(label))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.all_sources = !this.all_sources;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        v_flex()
            .id("review-sources")
            .role(Role::List)
            .aria_label("Source")
            .rounded(nerve_ui::style::radius::MD)
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.card)
            .children(rows.into_iter().enumerate().map(|(ix, row)| {
                div()
                    .when(ix > 0, |el| el.border_t_1().border_color(c.border.default))
                    .child(row)
            }))
            .into_any_element()
    }

    fn body(&self, review: &Detail, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = cx.theme().colors.clone();
        let highlight = review.state != TrustState::Trusted;
        let openable = self.source_project(cx).is_some();
        let heading = |text: &'static str| div().font_weight(FontWeight::MEDIUM).child(text);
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
            v_flex()
                .gap_1()
                .child(heading("What it can do"))
                .child(self.capabilities(&review.items, highlight, window, cx))
                .into_any_element(),
        );
        let files = review.sources.len();
        body.push(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_1()
                        .child(heading("Source"))
                        .when(files > 1, |el| {
                            el.child(
                                div()
                                    .text_color(c.text.muted)
                                    .child(format!("· {files} files")),
                            )
                        }),
                )
                .child(self.sources(&review.sources, highlight, openable, cx))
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

/// A sentence from the daemon, with `code` spans shown as inline code.
fn code_text(text: &str, window: &Window, cx: &App) -> StyledText {
    let c = &cx.theme().colors;
    let plain = window.text_style().font();
    let mut mono = plain.clone();
    mono.family = FONT_MONO.into();
    let mut shown = String::new();
    let mut runs = Vec::new();
    for (part, code) in code_spans(text) {
        shown.push_str(part);
        runs.push(TextRun {
            len: part.len(),
            font: if code { mono.clone() } else { plain.clone() },
            color: c.text.default,
            background_color: code.then_some(c.element.background),
            underline: None,
            strikethrough: None,
        });
    }
    StyledText::new(shown).with_runs(runs)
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
        let (index, total) = (self.queue.index, self.queue.targets.len());
        let busy = self.queue.busy;
        let title = match &review {
            Some(r) if r.state == TrustState::Trusted => format!("“{}”", r.name),
            Some(r) => format!("Trust “{}”?", r.name),
            None => "Review".to_string(),
        };
        let mut shell = DialogShell::new("configuration-review", &self.focus, title)
            .size(DialogSize::Small)
            .close_label("Close review");
        if let Some(review) = &review {
            let c = cx.theme().colors.clone();
            shell = shell
                .description(kind_line(review))
                .leading(
                    div()
                        .size(rems(2.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(nerve_ui::style::radius::MD)
                        .border_1()
                        .border_color(c.border.default)
                        .bg(c.surface.card)
                        .child(Icon::new(icon(review.target.kind)).size(IconSize::Medium)),
                )
                .title_adornment(
                    TrustStateBadge::new("review-state", review.state)
                        .changed(review.changed_since_decision),
                );
        }
        if total > 1 {
            shell = shell.header_action(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .child(
                        Label::new(format!("{} of {total}", index + 1))
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    )
                    .child(
                        IconButton::new("review-previous", IconName::ChevronLeft, "Previous")
                            .size(ControlSize::Small)
                            .disabled(!self.queue.has_previous() || busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.step(Queue::previous, window, cx)
                            })),
                    )
                    .child(
                        IconButton::new("review-next", IconName::ChevronRight, "Next")
                            .size(ControlSize::Small)
                            .disabled(!self.queue.has_next() || busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.step(Queue::next, window, cx)
                            })),
                    ),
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
            Some(review) => shell = shell.children(self.body(review, window, cx)),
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
                let details = self
                    .queue
                    .current()
                    .is_some_and(|t| settings_page(t, |_| None).is_some());
                let this = cx.weak_entity();
                let act = move |f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                    let this = this.clone();
                    move |window: &mut Window, cx: &mut App| {
                        let _ = this.update(cx, |this, cx| f(this, window, cx));
                    }
                };
                if details {
                    shell = shell.footer(
                        Button::new("review-details", "Details")
                            .on_click(cx.listener(|this, _, window, cx| this.details(window, cx))),
                    );
                }
                shell = shell.footer(div().flex_1()).footer(
                    TrustDecisionActions::new("review", review.state)
                        .size(ControlSize::Medium)
                        .busy(busy)
                        .on_skip(act(|this, w, cx| this.step(Queue::skip, w, cx)))
                        .on_trust(act(|this, w, cx| this.decide(true, w, cx)))
                        .on_decline(act(|this, w, cx| this.decide(false, w, cx)))
                        .on_revoke(act(|this, w, cx| this.decide(false, w, cx))),
                );
            }
            None => {
                let label = if index + 1 < total {
                    "Not now"
                } else {
                    "Close"
                };
                shell = shell.footer(Button::new("review-skip", label).on_click(
                    cx.listener(|this, _, window, cx| this.step(Queue::skip, window, cx)),
                ));
            }
        }
        shell
    }
}
