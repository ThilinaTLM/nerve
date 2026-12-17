//! Around the editor: the header row (suggestions and the activity island,
//! drawn by `island`), queued prompts, the context usage badge and the
//! microphone.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Entity, InteractiveElement, IntoElement,
    MouseButton, ParentElement, SharedString, Styled, Window, div, prelude::FluentBuilder,
    pulsating_between, px, rems,
};
use nerve_client::contracts::QueuedInputContent;
use nerve_ui::prelude::*;

use super::island::{
    self, AgentEntry, Header, HeaderActions, HeaderModel, Section, SuggestionEntry, render_header,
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

impl Composer {
    /// Suggestions on the left, the activity island on the right, one row.
    pub(super) fn render_header(
        &mut self,
        can_edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Header> {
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
        let lead = conversation.as_deref().and_then(|id| {
            store
                .summary(id)
                .and_then(|s| s.parent_conversation_id.clone())
                .or_else(|| {
                    store
                        .threads
                        .iter()
                        .map(|t| t.read(cx))
                        .find(|t| t.children.iter().any(|c| c.id == id))
                        .map(|t| t.id.clone())
                })
        });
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
                this.store.update(cx, |s, cx| s.open_conversation(id, cx));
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

    /// Prompts waiting for the next turn: send now, edit or discard.
    pub(super) fn render_queue(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.conversation_id()?.to_string();
        let thread = self.store.read(cx).thread_for(&id, cx)?;
        let queue: Vec<(String, String)> = thread
            .read(cx)
            .queue
            .iter()
            .filter_map(|q| match &q.content {
                QueuedInputContent::Variant0(text) if q.source.to_string() == "user" => {
                    Some((q.input_id.clone(), text.clone()))
                }
                _ => None,
            })
            .collect();
        if queue.is_empty() {
            return None;
        }
        let c = cx.theme().colors.clone();
        let conversation = id.clone();
        Some(
            v_flex()
                .gap_1()
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(c.border.variant)
                .bg(c.surface.well)
                .child(
                    h_flex()
                        .px_1()
                        .gap_1()
                        .child(
                            Label::new(format!("Queued for the next turn ({})", queue.len()))
                                .role(TextRole::Caption)
                                .color(TextColor::Muted),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("queue-force-push", "Send now")
                                .icon(IconName::ArrowUp)
                                .size(ControlSize::Small)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let id = conversation.clone();
                                    this.store.update(cx, |s, cx| s.force_push(id, cx));
                                })),
                        ),
                )
                .children(queue.into_iter().enumerate().map(|(ix, (input_id, text))| {
                    let edit_id = input_id.clone();
                    let edit_text = text.clone();
                    h_flex()
                        .gap_1()
                        .px_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Label::new(text.replace('\n', " ")).truncate()),
                        )
                        .child(
                            IconButton::new(("queue-edit", ix), IconName::Pencil, "Edit")
                                .size(ControlSize::Small)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let id = edit_id.clone();
                                    this.store.update(cx, |s, cx| s.cancel_input(id, cx));
                                    this.append_text(&edit_text, window, cx);
                                })),
                        )
                        .child(
                            IconButton::new(("queue-discard", ix), IconName::Trash2, "Discard")
                                .size(ControlSize::Small)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let id = input_id.clone();
                                    this.store.update(cx, |s, cx| s.cancel_input(id, cx));
                                })),
                        )
                }))
                .into_any_element(),
        )
    }

    /// The share of the context window the last response used.
    pub(super) fn render_context_badge(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.conversation_id()?.to_string();
        let store = self.store.read(cx);
        let thread = store.thread_for(&id, cx)?;
        let context: Option<ContextTokens> = thread.read(cx).transcript.context_tokens();
        let state = self.state.read(cx);
        let view = state.view(self.target.as_ref()?);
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
            .and_then(|v| v.as_f64());
        let usage = state.usage(&id).cloned();
        let compacting = self.compacting(cx);
        let busy = self.store.read(cx).is_busy(cx);
        let c = cx.theme().colors.clone();
        let tone_color = match percent {
            Some(p) if p >= 90.0 => c.destructive.fg,
            Some(p) if p >= 75.0 => c.warning.fg,
            _ => c.text.muted,
        };
        let label = percent.map_or("—".to_string(), |p| format!("{}%", p.round() as u64));
        let title = match (tokens, window_size) {
            (Some(t), Some(w)) => format!(
                "Context: {} / {} tokens",
                format_tokens(t),
                format_tokens(w)
            ),
            (None, Some(w)) => format!("Context usage unknown / {} tokens", format_tokens(w)),
            _ => "Context window unknown".to_string(),
        };
        let open = self.panel == Some(Panel::Context);

        let fraction = percent.unwrap_or(0.0) / 100.0;
        // A thin bar with a tick where auto-compaction starts.
        let meter = div()
            .relative()
            .w_full()
            .h(px(4.))
            .rounded_full()
            .bg(c.element.background)
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .bg(tone_color)
                    .w(gpui::relative(fraction.clamp(0.0, 1.0) as f32)),
            )
            .when_some(auto_compact, |el, at| {
                el.child(
                    div()
                        .absolute()
                        .top(px(-2.))
                        .left(gpui::relative((at / 100.0).clamp(0.0, 1.0) as f32))
                        .w(px(1.))
                        .h(px(8.))
                        .bg(c.text.muted),
                )
            });
        let row = |label: String, value: String| {
            h_flex()
                .gap_2()
                .child(Label::new(label).color(TextColor::Muted))
                .child(div().flex_1())
                .child(Label::new(value))
        };
        let divider = || div().h(px(1.)).w_full().bg(c.border.default);
        let summary = {
            let mut parts = Vec::new();
            if let Some(p) = percent {
                parts.push(format!("{}% used", p.round() as u64));
            }
            if let (Some(at), Some(w)) = (auto_compact, window_size) {
                let at_tokens = (w as f64 * at / 100.0) as u64;
                parts.push(format!("auto-compacts at {}", format_tokens(at_tokens)));
                if let Some(t) = tokens {
                    parts.push(format!(
                        "{} left",
                        format_tokens(at_tokens.saturating_sub(t))
                    ));
                }
            }
            parts.join(" · ")
        };
        let used = match (tokens, window_size) {
            (Some(t), Some(w)) => format!("{} / {}", format_tokens(t), format_tokens(w)),
            (None, Some(w)) => format!("— / {}", format_tokens(w)),
            _ => "—".to_string(),
        };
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
                    .child(row("Used".into(), used))
                    .child(meter)
                    .when(!summary.is_empty(), |el| {
                        el.child(Label::new(summary).color(TextColor::Muted))
                    }),
            )
            .when_some(usage, |el, usage| {
                let tokens = |n: u64| format!("{} tokens", format_tokens(n));
                // Prompt tokens include cache reads and writes (web metrics).
                let input = usage.total.input as u64
                    + usage.total.cache_read as u64
                    + usage.total.cache_write as u64;
                let cached = usage.total.cache_read as u64;
                let cached_share = if input > 0 {
                    format!(
                        " · {}%",
                        (cached as f64 / input as f64 * 100.0).round() as u64
                    )
                } else {
                    String::new()
                };
                el.child(divider()).child(
                    v_flex()
                        .px_2p5()
                        .py_2p5()
                        .gap_2()
                        .child(Label::new("Token usage"))
                        .child(row("Input".into(), tokens(input)))
                        .child(row(
                            "Cached input".into(),
                            format!("{}{cached_share}", tokens(cached)),
                        ))
                        .child(row("Output".into(), tokens(usage.total.output as u64)))
                        .when(usage.subagent_count > 0, |el| {
                            el.child(row(
                                format!("Sub-agents ({})", usage.subagent_count),
                                tokens(usage.subagents.total_tokens as u64),
                            ))
                        })
                        .when(usage.total.cost > 0.0, |el| {
                            el.child(row("Cost".into(), format!("${:.2}", usage.total.cost)))
                        }),
                )
            })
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
                    .disabled(compacting || busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let id = id.clone();
                        this.store.update(cx, |s, cx| s.compact(id, cx));
                        this.close_panel(window, cx);
                    })),
                ),
            );
        // As the web's context tab: a usage ring and the percentage.
        let trigger = ButtonLike::new("composer-context", SharedString::from(title))
            .size(ControlSize::Large)
            .muted()
            .expanded(open)
            .selected(open)
            .child(
                ProgressRing::new((percent.unwrap_or(0.0) / 100.0) as f32)
                    .color(tone_color)
                    .hole(c.surface.card),
            )
            .when(percent.is_some(), |el| {
                el.child(
                    div()
                        .whitespace_nowrap()
                        .when(tone_color != c.text.muted, |el| el.text_color(tone_color))
                        .child(label),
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

    /// The dictation chip at the start of the editor while recording or
    /// transcribing ("Listening 0:15"), as in the web composer.
    pub(super) fn render_dictation_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (label, elapsed) = match &self.voice {
            Voice::Recording { recorder, .. } => ("Listening", Some(recorder.elapsed())),
            Voice::Transcribing { .. } => ("Transcribing", None),
            Voice::Idle => return None,
        };
        let c = cx.theme().colors.clone();
        let dot = match elapsed {
            Some(_) => div()
                .flex_none()
                .size(rems(0.625))
                .rounded_full()
                .bg(c.destructive.fg)
                .with_animation(
                    "dictation-pulse",
                    Animation::new(Duration::from_millis(1200))
                        .repeat()
                        .with_easing(pulsating_between(0.35, 1.0)),
                    |dot, delta| dot.opacity(delta),
                )
                .into_any_element(),
            None => Spinner::new()
                .size(IconSize::XSmall)
                .color(TextColor::Muted)
                .into_any_element(),
        };
        Some(
            h_flex()
                .id("composer-dictation")
                .flex_none()
                .w(rems(8.75))
                .h(rems(1.25))
                .mt(rems(0.0625))
                .px_1p5()
                .gap_1()
                .rounded(rems(0.25))
                .border_1()
                .border_color(c.destructive.border)
                .bg(c.element.background)
                .text_role(TextRole::Ui)
                .child(dot)
                .child(div().flex_1().child(label))
                .when_some(elapsed, |el, elapsed| {
                    let secs = elapsed.as_secs();
                    el.child(
                        Label::new(format!("{}:{:02}", secs / 60, secs % 60))
                            .color(TextColor::Muted),
                    )
                })
                .into_any_element(),
        )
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
                    Voice::Recording { .. } => this.cancel_recording(cx),
                    Voice::Transcribing { .. } => {
                        this.voice = Voice::Idle;
                        cx.notify();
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
}

/// The activity island's frame (the fixture's strip uses it too).
pub(crate) fn island_frame(cx: &App) -> gpui::Stateful<gpui::Div> {
    island::capsule_frame(cx)
}

/// The island's "Jump to latest" segment, sliding in from the end. `lead`:
/// it follows other segments. The owner keeps rendering it after `shown`
/// turns false, until `on_exited`.
pub(crate) fn latest_segment(
    latest: &Entity<LatestLink>,
    shown: bool,
    lead: bool,
    on_exited: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    LatestSegment {
        latest: latest.clone(),
        shown,
        lead,
        on_exited: Rc::new(on_exited),
    }
}

#[derive(gpui::IntoElement)]
struct LatestSegment {
    latest: Entity<LatestLink>,
    shown: bool,
    lead: bool,
    on_exited: island::Callback,
}

impl gpui::RenderOnce for LatestSegment {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        island::latest_capsule_segment(&self.latest, self.shown, self.lead, self.on_exited, cx)
    }
}
