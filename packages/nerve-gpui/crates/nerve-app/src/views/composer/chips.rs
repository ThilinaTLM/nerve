//! Around the editor: the header row (suggestions and the activity island,
//! drawn by `island`), the context usage badge and the microphone. Queued
//! prompts are transcript rows with their own actions, as on the web.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::motion::{CUBIC_OUT, TOOLBAR_REVEAL, Tween};
use nerve_ui::prelude::*;

use super::island::{
    self, HeaderActions, HeaderModel, Section, SuggestionEntry, WorkEntry, render_header,
};
use super::{Composer, Panel};
use crate::views::transcript::LatestLink;

fn suggestion_icon(name: &str) -> IconName {
    match name {
        "create-pr" | "create-pull-request" | "open-pr" => IconName::GitPullRequest,
        "commit" | "commit-changes" => IconName::GitCommit,
        "review" | "review-changes" => IconName::Eye,
        "fix-checks" | "fix-ci" => IconName::Wrench,
        _ => IconName::Lightbulb,
    }
}

impl Composer {
    /// Suggestions on the left, the activity island at the top right.
    pub(super) fn render_header(
        &mut self,
        can_edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let model = self.header_model(can_edit, cx);
        let actions = self.header_actions(cx);
        render_header(&model, &actions, window, cx)
    }

    fn header_model(&mut self, can_edit: bool, cx: &mut Context<Self>) -> HeaderModel {
        let project = self.project_id(cx);
        let conversation = self.conversation_id().map(str::to_string);
        let hub = self.hub.read(cx);
        let busy = hub.is_busy(cx);
        let suggestions: Vec<SuggestionEntry> = project
            .as_deref()
            .and_then(|p| self.state.read(cx).suggestions(p, conversation.as_deref()))
            .map(|list| {
                list.iter()
                    .map(|s| SuggestionEntry {
                        label: s.label.clone().into(),
                        prompt: s.prompt.clone(),
                        icon: suggestion_icon(&s.name),
                        detail: s
                            .description
                            .clone()
                            .unwrap_or_else(|| s.prompt.clone())
                            .into(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let viewed = conversation.clone().unwrap_or_default();
        // In a sub-agent, the island shows the lead's team and a way back.
        // Sub-agent summaries live in their parent thread's `children`.
        let lead = hub.viewing_agent(cx).map(str::to_string);
        let team = lead.clone().or(conversation.clone());
        let (agents, commands) = conversation
            .as_deref()
            .and_then(|id| hub.conversation(id, cx).map(|t| (id, t)))
            .map(|(_, thread)| {
                let own = thread.read(cx);
                let children = team
                    .as_deref()
                    .filter(|t| Some(*t) != conversation.as_deref())
                    .and_then(|t| hub.conversation(t, cx))
                    .map(|t| t.read(cx).children.clone())
                    .unwrap_or_else(|| own.children.clone());
                (
                    island::agent_entries(&children, &viewed, self.state.read(cx)),
                    island::command_entries(&own.async_bash),
                )
            })
            .unwrap_or_default();
        self.tick_activity(&agents, &commands, cx);
        let latest_shown = self
            .latest
            .as_ref()
            .is_some_and(|(latest, _)| latest.read(cx).shown());
        self.latest_mounted |= latest_shown;
        let latest = self
            .latest
            .as_ref()
            .filter(|_| self.latest_mounted)
            .map(|(latest, _)| (latest.clone(), latest_shown));
        HeaderModel {
            suggestions,
            suggestions_enabled: can_edit,
            busy,
            agents,
            commands,
            lead,
            open: match self.panel {
                Some(Panel::Activity(section)) => Some(section),
                _ => None,
            },
            show_folded: self.show_folded,
            latest,
            layout: self.header_layout.clone(),
        }
    }

    /// Keeps the running times of the open list current.
    fn tick_activity(
        &mut self,
        agents: &[WorkEntry],
        commands: &[WorkEntry],
        cx: &mut Context<Self>,
    ) {
        let listed = match self.panel {
            Some(Panel::Activity(Section::Agents)) => agents,
            Some(Panel::Activity(Section::Commands)) => commands,
            _ => &[],
        };
        if !listed.iter().any(|entry| entry.state.live()) {
            self.activity_tick = None;
        } else if self.activity_tick.is_none() {
            self.activity_tick = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn header_actions(&self, cx: &Context<Self>) -> HeaderActions {
        let this = self.weak(cx);
        let with = |f: fn(&mut Composer, String, &mut Window, &mut Context<Composer>)| {
            let this = this.clone();
            Rc::new(move |id: String, window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| f(this, id, window, cx));
            }) as Rc<dyn Fn(String, &mut Window, &mut App)>
        };
        let plain = |f: fn(&mut Composer, &mut Window, &mut Context<Composer>)| {
            let this = this.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| f(this, window, cx));
            }) as Rc<dyn Fn(&mut Window, &mut App)>
        };
        let toggle = {
            let this = this.clone();
            Rc::new(move |section: Section, window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.toggle_panel(Panel::Activity(section), window, cx)
                });
            })
        };
        HeaderActions {
            toggle,
            dismiss: plain(|this, window, cx| this.close_panel(window, cx)),
            toggle_folded: plain(|this, _, cx| {
                this.show_folded = !this.show_folded;
                cx.notify();
            }),
            open_agent: with(|this, id, window, cx| {
                this.close_panel(window, cx);
                this.hub.update(cx, |s, cx| s.open_agent(id, cx));
            }),
            open_command: with(|this, id, window, cx| {
                this.close_panel(window, cx);
                this.hub.update(cx, |s, cx| s.open_task(&id, cx));
            }),
            stop_agent: with(|this, id, _, cx| {
                this.hub.update(cx, |s, cx| s.stop_conversation(id, cx));
            }),
            stop_command: with(|this, id, _, cx| {
                let Some(conversation) = this.conversation_id().map(str::to_string) else {
                    return;
                };
                this.hub
                    .update(cx, |s, cx| s.cancel_async_bash(&conversation, id, cx));
            }),
            send: with(|this, prompt, _, cx| this.send_text(prompt, cx)),
            draft: with(|this, prompt, window, cx| this.append_text(&prompt, window, cx)),
            latest_exited: plain(|this, _, cx| {
                this.latest_mounted = false;
                cx.notify();
            }),
            relayout: plain(|_, _, cx| cx.notify()),
        }
    }

    /// Stop in the send cluster while the conversation runs, and while it
    /// collapses out after the run (see [`stop_button`]).
    pub(super) fn render_stop(
        &mut self,
        stoppable: bool,
        stopping: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Its exit only ends where it began: a phone's composer changes form
        // or leaves meanwhile, and would keep an invisible button.
        self.stop_mounted = stoppable || (self.stop_mounted && !super::is_phone_layout());
        if !self.stop_mounted {
            return None;
        }
        let this = cx.weak_entity();
        let exited = this.clone();
        Some(stop_button(
            stoppable,
            stopping,
            move |_, cx| {
                let _ = this.update(cx, |this, cx| this.stop(cx));
            },
            move |_, cx| {
                let _ = exited.update(cx, |this, cx| {
                    this.stop_mounted = false;
                    cx.notify();
                });
            },
            cx,
        ))
    }
}

/// The activity island's frame (the fixture's strip uses it too).
pub(crate) fn island_frame(cx: &App) -> gpui::Stateful<gpui::Div> {
    island::capsule_frame(cx)
}

/// The island's "Jump to latest" segment, sliding in from the end. The
/// owner keeps rendering it after `shown` turns false, until `on_exited`.
pub(crate) fn latest_segment(
    latest: &Entity<LatestLink>,
    shown: bool,
    on_exited: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    island::latest_capsule_segment(latest, shown, false, Rc::new(on_exited), cx)
}

/// A toolbar control that grows in from zero width and collapses back
/// out (the web composer's `revealAction`: width and opacity, 180 ms
/// `cubicOut`). Reduced motion shows and hides it at once.
#[derive(gpui::IntoElement)]
struct ToolbarReveal {
    present: bool,
    width: gpui::Rems,
    on_exited: island::Callback,
    child: AnyElement,
}

impl gpui::RenderOnce for ToolbarReveal {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state("composer-stop-reveal", cx, |_, _| Tween::at(0.));
        let now = cx.background_executor().now();
        let reduce_motion = cx.reduce_motion();
        let target = if self.present { 1. } else { 0. };
        let frame = state.update(cx, |tween, _| {
            tween.frame(now, target, TOOLBAR_REVEAL, CUBIC_OUT, reduce_motion)
        });
        if frame.animating {
            window.request_animation_frame();
        }
        if frame.settled && !self.present {
            let handler = self.on_exited;
            window.defer(cx, move |window, cx| handler(window, cx));
        }
        h_flex()
            .flex_none()
            .w(rems(self.width.0 * frame.value))
            .overflow_hidden()
            .opacity(frame.value)
            .child(self.child)
    }
}

/// Stop, as the web's: the ui-kit's destructive icon button (an 8%
/// destructive fill and a 16 px destructive square, no border; a deeper
/// tint on hover; half opacity and a spinner while stopping). It grows into
/// the send cluster and collapses out of it (`revealAction`), so the mic
/// and Send slide instead of jumping; `on_exited` fires once it has
/// collapsed after `shown` turned false.
pub(crate) fn stop_button(
    shown: bool,
    stopping: bool,
    on_stop: impl Fn(&mut Window, &mut App) + 'static,
    on_exited: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let label = if stopping {
        "Stopping generation"
    } else {
        "Stop generation"
    };
    let glyph = if stopping {
        Spinner::new()
            .size(IconSize::Large)
            .color(Tone::Destructive)
            .into_any_element()
    } else {
        Icon::new(IconName::Square)
            .size(IconSize::Large)
            .color(Tone::Destructive)
            .into_any_element()
    };
    let size = ControlSize::Large;
    let button = if stopping {
        // The web dims the destructive look rather than greying it.
        h_flex()
            .id("composer-stop")
            .role(gpui::Role::Button)
            .aria_label(label)
            .flex_none()
            .size(size.height())
            .justify_center()
            .rounded(nerve_ui::style::radius::MD)
            .border_1()
            .border_color(gpui::transparent_black())
            .bg(c.destructive.fg.opacity(0.08))
            .opacity(0.5)
            .cursor_not_allowed()
            .child(glyph)
            .into_any_element()
    } else {
        div()
            .id("composer-stop-tip")
            .flex_none()
            .tooltip(Tooltip::with_shortcut(
                label,
                crate::actions::hint(&crate::actions::StopRun, cx),
            ))
            .child(
                ButtonLike::new("composer-stop", label)
                    .style(ButtonStyle::Destructive)
                    .size(size)
                    .square()
                    // Collapsing out after the run ended: inert.
                    .when(shown, |el| {
                        el.on_click(move |_, window, cx| on_stop(window, cx))
                    })
                    .child(glyph),
            )
            .into_any_element()
    };
    ToolbarReveal {
        present: shown,
        width: size.height(),
        on_exited: Rc::new(on_exited),
        child: button,
    }
    .into_any_element()
}
