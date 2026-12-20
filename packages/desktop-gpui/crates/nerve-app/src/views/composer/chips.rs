//! Around the editor: the header row (suggestions and the activity island,
//! drawn by `island`), the context usage badge and the microphone. Queued
//! prompts are transcript rows with their own actions, as on the web.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
    rems,
};
use nerve_ui::Atom;
use nerve_ui::motion::{CUBIC_OUT, TOOLBAR_REVEAL, Tween};
use nerve_ui::prelude::*;

use super::island::{
    self, AgentEntry, HeaderActions, HeaderModel, Section, SuggestionEntry, render_header,
};
use super::{Composer, Panel, Voice};
use crate::transcript::ContextTokens;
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

/// Token counts as the web's context panel shows them: `818`, `4.5k`,
/// `39k`, `1.0M`.
fn format_tokens(tokens: u64) -> String {
    match tokens {
        t if t >= 1_000_000 => format!("{:.1}M", t as f64 / 1_000_000.0),
        t if t >= 10_000 => format!("{}k", (t as f64 / 1_000.0).round() as u64),
        t if t >= 1_000 => format!("{:.1}k", t as f64 / 1_000.0),
        t => t.to_string(),
    }
}

/// Recorded usage of one agent or of its sub-agents, as the web's
/// `conversationUsageMetrics`.
struct UsageMetrics {
    prompt: u64,
    cached: u64,
    output: u64,
    responses: u64,
    warm_count: u64,
    warm_cost: f64,
}

/// The usage parts of the generated contract share their fields, not a type.
macro_rules! metrics {
    ($u:expr) => {
        UsageMetrics {
            prompt: ($u.input + $u.cache_read + $u.cache_write) as u64,
            cached: $u.cache_read as u64,
            output: $u.output as u64,
            responses: $u.response_count,
            warm_count: $u.cache_warm_count,
            warm_cost: $u.cache_warm_cost,
        }
    };
}

/// The cache rate expected after this many responses (web
/// `CACHE_HEALTH_TIERS`).
fn expected_cache_rate(responses: u64) -> Option<f64> {
    [(50, 85.0), (30, 80.0), (20, 70.0), (10, 50.0)]
        .into_iter()
        .find(|(after, _)| responses > *after)
        .map(|(_, rate)| rate)
}

impl UsageMetrics {
    fn cache_rate(&self) -> Option<f64> {
        (self.prompt > 0).then(|| self.cached as f64 / self.prompt as f64 * 100.0)
    }

    /// Low prompt cache for this many requests, as the web warns.
    fn cache_warning(&self) -> Option<String> {
        let expected = expected_cache_rate(self.responses)?;
        let rate = self.cache_rate().filter(|r| *r < expected)?;
        Some(format!(
            "Low prompt cache: {}% of input was cached across {} requests (expected at least {}% by now). Uncached input costs more.",
            rate.round() as u64,
            self.responses,
            expected as u64
        ))
    }

    fn warm_note(&self) -> Option<String> {
        if self.warm_count == 0 {
            return None;
        }
        let refreshes = format!(
            "{} prompt cache {}",
            self.warm_count,
            if self.warm_count == 1 {
                "refresh"
            } else {
                "refreshes"
            }
        );
        Some(if self.warm_cost > 0.0 {
            let cost = if self.warm_cost < 0.01 {
                "<$0.01".to_string()
            } else {
                format!("${:.2}", self.warm_cost)
            };
            format!("Includes {cost} for {refreshes}")
        } else {
            format!("Includes {refreshes}")
        })
    }

    /// Input, cached input and output rows; `None` before any response.
    fn rows(&self) -> Option<Vec<AnyElement>> {
        if self.responses == 0 {
            return None;
        }
        let row = |label: &'static str, value: String| {
            h_flex()
                .gap_2()
                .child(Label::new(label).color(TextColor::Muted))
                .child(div().flex_1())
                .child(Label::new(value))
                .into_any_element()
        };
        let tokens = |n: u64| format!("{} tokens", format_tokens(n));
        let rate = self.cache_rate().map_or("Unavailable".to_string(), |r| {
            format!("{}%", r.round() as u64)
        });
        let mut rows = vec![
            row("Input", tokens(self.prompt)),
            row("Cached input", format!("{} · {rate}", tokens(self.cached))),
            row("Output", tokens(self.output)),
        ];
        if let Some(note) = self.warm_note() {
            rows.push(
                Label::new(note)
                    .role(TextRole::Caption)
                    .color(TextColor::Muted)
                    .into_any_element(),
            );
        }
        Some(rows)
    }
}

fn cache_warning_shown(own: &Option<UsageMetrics>) -> bool {
    own.as_ref().is_some_and(|m| m.cache_warning().is_some())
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
        let store = self.store.read(cx);
        let busy = store.is_busy(cx);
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
        let lead = store.viewing_agent().map(str::to_string);
        let team = lead.clone().or(conversation.clone());
        let (agents, commands) = conversation
            .as_deref()
            .and_then(|id| store.thread_for(id, cx).map(|t| (id, t)))
            .map(|(_, thread)| {
                let own = thread.read(cx);
                let children = team
                    .as_deref()
                    .filter(|t| Some(*t) != conversation.as_deref())
                    .and_then(|t| store.thread_for(t, cx))
                    .map(|t| t.read(cx).children.clone())
                    .unwrap_or_else(|| own.children.clone());
                (
                    children
                        .iter()
                        .map(|a| AgentEntry::of(a, &viewed))
                        .collect(),
                    island::command_entries(&own.async_bash),
                )
            })
            .unwrap_or_default();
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
                this.store.update(cx, |s, cx| s.open_agent(id, cx));
            }),
            stop_command: with(|this, id, _, cx| {
                this.store.update(cx, |s, cx| s.cancel_async_bash(id, cx));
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

    /// The share of the context window the last response used, and the
    /// web's context popover (`ContextProgressBadge.svelte`). Drafts show it
    /// too, with the model's window and no usage yet.
    pub(super) fn render_context_badge(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let target = self.target.clone()?;
        let id = self.conversation_id().map(str::to_string);
        let store = self.store.read(cx);
        let context: Option<ContextTokens> = id
            .as_deref()
            .and_then(|id| store.thread_for(id, cx))
            .and_then(|t| t.read(cx).transcript.context_tokens());
        let state = self.state.read(cx);
        let view = state.view(&target);
        let model = context
            .as_ref()
            .map(|c| crate::composer::settings::ModelRef {
                provider: c.provider.clone(),
                model_id: c.model_id.clone(),
            })
            .or_else(|| view.and_then(|v| v.resolution.model()));
        let window_size = model
            .as_ref()
            .and_then(|m| state.model_info(m))
            .map(|m| m.context_window)
            .filter(|w| *w > 0);
        let tokens = context.as_ref().map(|c| c.tokens);
        let percent = tokens
            .zip(window_size)
            .map(|(t, w)| t as f64 / w as f64 * 100.0);
        let auto_compact = view
            .and_then(|v| {
                v.resolution
                    .settings
                    .pointer("/compaction/thresholdPercent")
            })
            .and_then(|v| v.as_f64())
            .zip(window_size)
            .map(|(at, w)| (w as f64 * at / 100.0) as u64);
        let usage = id.as_deref().and_then(|id| state.usage(id)).cloned();
        let compacting = self.compacting(cx);
        let busy = self.store.read(cx).is_busy(cx);
        let c = cx.theme().colors.clone();
        let tone_color = match percent {
            Some(p) if p >= 90.0 => c.destructive.fg,
            Some(p) if p >= 75.0 => c.warning.fg,
            _ => c.text.muted,
        };
        let meter_color = match percent {
            Some(p) if p >= 75.0 => tone_color,
            _ => cx.theme().status(Tone::Brand).fg,
        };
        let title = match (tokens, window_size) {
            (Some(t), Some(w)) => format!("Context: {t} / {w} tokens"),
            (None, Some(w)) => format!("Context usage unknown / {w} tokens"),
            _ => "Context window unknown".to_string(),
        };
        let open = self.panel == Some(Panel::Context);
        let own = usage.as_ref().map(|u| metrics!(u.own));
        let subagents = usage.as_ref().map(|u| metrics!(u.subagents));
        let subagent_count = usage.as_ref().map_or(0, |u| u.subagent_count);
        let cache_warning = own.as_ref().and_then(UsageMetrics::cache_warning);

        let fraction = percent.unwrap_or(0.0) / 100.0;
        // A thin bar with a tick where auto-compaction starts.
        let meter = div()
            .relative()
            .w_full()
            .h(px(4.))
            .rounded_full()
            .bg(c.border.default)
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .bg(meter_color)
                    .w(gpui::relative(fraction.clamp(0.0, 1.0) as f32)),
            )
            .when_some(auto_compact.zip(window_size), |el, (at, w)| {
                el.child(
                    div()
                        .absolute()
                        .top(px(-2.))
                        .left(gpui::relative((at as f32 / w as f32).clamp(0.0, 1.0)))
                        .w(px(1.))
                        .h(px(8.))
                        .bg(c.text.muted),
                )
            });
        let caption = match (percent, tokens) {
            (Some(p), Some(t)) => {
                let left = match auto_compact {
                    Some(at) if t < at => format!(
                        "auto-compacts at {} · {} left",
                        format_tokens(at),
                        format_tokens(at - t)
                    ),
                    _ => window_size.map_or("remaining unknown".to_string(), |w| {
                        format!("{} remaining", format_tokens(w.saturating_sub(t)))
                    }),
                };
                format!("{}% used · {left}", p.round() as u64)
            }
            _ => format!(
                "Available after the next response · {} window",
                window_size.map_or("—".to_string(), format_tokens)
            ),
        };
        let used = match (tokens, window_size) {
            (Some(t), Some(w)) => format!("{} / {}", format_tokens(t), format_tokens(w)),
            _ => "—".to_string(),
        };
        let divider = || div().h(px(1.)).w_full().bg(c.border.variant);
        let note = |text: &str| Label::new(text.to_string()).color(TextColor::Muted);
        let section = |label: String, body: Vec<AnyElement>| {
            v_flex()
                .px_2p5()
                .py_2p5()
                .gap_2()
                .child(Label::new(label).color(TextColor::Muted))
                .children(body)
        };
        let not_yet = |text: &str| vec![note(text).into_any_element()];
        let sections: Vec<AnyElement> = match (&own, &subagents) {
            (Some(own), Some(subs)) if subagent_count > 0 => vec![
                section(
                    "This agent".into(),
                    own.rows()
                        .unwrap_or_else(|| not_yet("Available after the first response.")),
                )
                .into_any_element(),
                divider().into_any_element(),
                section(
                    format!("Sub-agents ({subagent_count})"),
                    subs.rows().unwrap_or_else(|| not_yet("No responses yet.")),
                )
                .into_any_element(),
            ],
            (Some(own), _) => vec![
                section(
                    "Token usage".into(),
                    own.rows()
                        .unwrap_or_else(|| not_yet("Available after the first response.")),
                )
                .into_any_element(),
            ],
            _ => vec![
                section(
                    "Token usage".into(),
                    not_yet(if id.is_some() {
                        "Loading…"
                    } else {
                        "Available after the first response."
                    }),
                )
                .into_any_element(),
            ],
        };
        let compact_disabled = compacting || busy || id.is_none();
        let panel = v_flex()
            .w(rems(20.))
            .text_role(TextRole::Ui)
            .child(
                h_flex()
                    .min_h(rems(2.))
                    .px_2p5()
                    .child(Label::new("Context").weight(gpui::FontWeight::MEDIUM)),
            )
            .child(
                v_flex()
                    .px_2p5()
                    .pb_2p5()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(Label::new("Used").color(TextColor::Muted))
                            .child(div().flex_1())
                            .child(Label::new(used)),
                    )
                    .child(meter)
                    .child(note(&caption))
                    .when_some(cache_warning, |el, warning| {
                        el.child(
                            h_flex()
                                .items_start()
                                .gap_2()
                                .child(
                                    Icon::new(IconName::TriangleAlert)
                                        .size(IconSize::Small)
                                        .color(Tone::Warning),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Label::new(warning).color(Tone::Warning)),
                                ),
                        )
                    }),
            )
            .child(divider())
            .children(sections)
            .child(divider())
            .child(
                h_flex().p_1().justify_center().child(
                    Button::new(
                        "context-compact",
                        if compacting {
                            "Compacting…"
                        } else {
                            "Compact context"
                        },
                    )
                    .icon(IconName::FoldVertical)
                    .disabled(compact_disabled)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(id) = this.conversation_id().map(str::to_string) {
                            this.store.update(cx, |s, cx| s.compact(id, cx));
                        }
                        this.close_panel(window, cx);
                    })),
                ),
            );
        // As the web's context tab: a usage ring and the percentage; a
        // warning sign instead of the ring when the prompt cache is low.
        let trigger = ButtonLike::new("composer-context", SharedString::from(title))
            .size(ControlSize::Large)
            .muted()
            .expanded(open)
            .selected(open)
            .child(if cache_warning_shown(&own) {
                Icon::new(IconName::TriangleAlert)
                    .size(IconSize::Small)
                    .color(Tone::Warning)
                    .into_any_element()
            } else {
                ProgressRing::new((percent.unwrap_or(0.0) / 100.0) as f32)
                    .color(tone_color)
                    .hole(c.surface.card)
                    .into_any_element()
            })
            .when_some(percent, |el, p| {
                el.child(
                    div()
                        .whitespace_nowrap()
                        .when(tone_color != c.text.muted, |el| el.text_color(tone_color))
                        .child(format!("{}%", p.round() as u64)),
                )
            })
            .on_click(
                cx.listener(|this, _, window, cx| this.toggle_panel(Panel::Context, window, cx)),
            );
        Some(
            Popover::new("context-popover", trigger)
                .placement(PopoverPlacement::AboveEnd)
                .arrow(true)
                .when(open, |p| p.content(panel))
                .on_dismiss(self.dismiss_handler(cx))
                .into_any_element(),
        )
    }

    /// Mirrors the voice state onto the editor's inline dictation chip
    /// ("Listening 0:15", "Transcribing"), anchored where dictation started,
    /// as in the web composer.
    pub(super) fn sync_dictation_chip(&mut self, cx: &mut Context<Self>) {
        let (label, color) = match &self.voice {
            Voice::Recording { recorder, .. } => {
                let secs = recorder.elapsed().as_secs();
                (
                    format!("Listening {}:{:02}", secs / 60, secs % 60),
                    TextColor::Status(Tone::Destructive),
                )
            }
            Voice::Transcribing { .. } => ("Transcribing".to_string(), TextColor::Muted),
            Voice::Idle => {
                self.input.update(cx, |input, cx| {
                    input.remove_inline_chip(cx);
                });
                return;
            }
        };
        self.input.update(cx, |input, cx| {
            let Some(offset) = input.inline_chip_offset() else {
                return;
            };
            let chip = Atom {
                range: offset..offset,
                label: label.into(),
                icon: IconName::Mic,
                icon_color: color,
                title: None,
            };
            input.set_inline_chip(offset, chip, cx);
        });
    }

    /// Record a voice prompt; right-click cancels.
    pub(super) fn render_mic(&mut self, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let (icon, name, style) = match &self.voice {
            Voice::Idle => (IconName::Mic, "Record voice prompt", ButtonStyle::Filled),
            Voice::Recording { .. } => (
                IconName::Mic,
                "Stop recording; right-click to cancel",
                ButtonStyle::Tinted(Tone::Destructive),
            ),
            Voice::Transcribing { .. } => (IconName::X, "Cancel transcription", ButtonStyle::Ghost),
        };
        let level = match &self.voice {
            Voice::Recording { recorder, .. } => Some(recorder.level()),
            _ => None,
        };
        let c = cx.theme().colors.clone();
        h_flex()
            .id("composer-mic-wrap")
            .relative()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| match this.voice {
                    Voice::Recording { .. } | Voice::Transcribing { .. } => {
                        this.cancel_recording(cx)
                    }
                    Voice::Idle => {}
                }),
            )
            .child(
                IconButton::new("composer-mic", icon, name)
                    .style(style)
                    .size(ControlSize::Large)
                    .icon_size(IconSize::Large)
                    .disabled(!enabled && matches!(self.voice, Voice::Idle))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_recording(cx))),
            )
            .when_some(level, |el, level| {
                // A dot that grows with the input level.
                let size = 4.0 + 6.0 * level.clamp(0.0, 1.0);
                el.child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .size(px(size))
                        .rounded_full()
                        .bg(c.destructive.fg),
                )
            })
            .into_any_element()
    }
    /// Stop in the send cluster while the conversation runs, and while it
    /// collapses out after the run (see [`stop_button`]).
    pub(super) fn render_stop(
        &mut self,
        stoppable: bool,
        stopping: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.stop_mounted |= stoppable;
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
) -> impl IntoElement {
    island::latest_capsule_segment(latest, shown, Rc::new(on_exited))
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
            .tooltip(Tooltip::text(label))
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
