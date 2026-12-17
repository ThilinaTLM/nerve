//! Around the editor: prompt suggestion chips and the Agents / Commands
//! activity chips above it, queued prompts, the context usage badge and the
//! microphone.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, ElementId, Entity, InteractiveElement,
    IntoElement, MouseButton, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, pulsating_between, px, rems,
};
use nerve_client::contracts::{AsyncBashStatus, ConversationSummaryStatus, QueuedInputContent};
use nerve_ui::motion::{MotionProfile, PresenceState};
use nerve_ui::prelude::*;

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
    /// Suggestion chips on the left, activity chips on the right.
    pub(super) fn render_header(
        &mut self,
        can_edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let project = self.project_id(cx);
        let conversation = self.conversation_id().map(str::to_string);
        let busy = self.store.read(cx).is_busy(cx);
        let suggestions: Vec<_> = project
            .as_deref()
            .and_then(|p| self.state.read(cx).suggestions(p, conversation.as_deref()))
            .map(|list| list.to_vec())
            .unwrap_or_default();
        let show_suggestions = can_edit && !suggestions.is_empty();
        let hint = if busy {
            "Click to queue"
        } else {
            "Click to send"
        };

        let _ = hint;
        let activity = self.render_activity(window, cx);
        let chips: Vec<_> = suggestions
            .into_iter()
            .enumerate()
            .map(|(ix, s)| {
                let prompt = s.prompt.clone();
                let draft = s.prompt.clone();
                // Click sends (or queues); right-click puts it in the editor first.
                div()
                    .id(("suggestion-wrap", ix))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, window, cx| {
                            this.append_text(&draft, window, cx)
                        }),
                    )
                    .child(
                        Button::new(("suggestion", ix), s.label.clone())
                            .icon(suggestion_icon(&s.name))
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send_text(prompt.clone(), cx)
                            })),
                    )
            })
            .collect();

        h_flex()
            .w_full()
            .gap_1()
            .items_end()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .gap_1()
                    .when(show_suggestions, |el| el.children(chips)),
            )
            .children(activity)
            .into_any_element()
    }

    /// "Agents N" and "Commands N" with their lists, and "Jump to latest".
    fn render_activity(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.conversation_id()?.to_string();
        let thread = self.store.read(cx).thread_for(&id, cx)?;
        let thread = thread.read(cx);
        let agents = thread.children.clone();
        let running_commands: Vec<_> = thread
            .async_bash
            .iter()
            .filter(|b| b.status == AsyncBashStatus::Running)
            .cloned()
            .collect();
        let mut settled: Vec<_> = thread
            .async_bash
            .iter()
            .filter(|b| b.status != AsyncBashStatus::Running)
            .cloned()
            .collect();
        settled.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        settled.truncate(5);
        let commands: Vec<_> = running_commands.iter().cloned().chain(settled).collect();
        let latest_shown = self
            .latest
            .as_ref()
            .is_some_and(|(latest, _)| latest.read(cx).shown());
        self.latest_mounted |= latest_shown;
        if agents.is_empty() && commands.is_empty() && !self.latest_mounted {
            return None;
        }
        let agents_running = agents
            .iter()
            .filter(|a| {
                matches!(
                    a.status,
                    ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting
                )
            })
            .count();
        let count = |running: usize, total: usize| {
            if running > 0 {
                format!("{running}/{total}")
            } else {
                total.to_string()
            }
        };

        // "Jump to latest" sits outside the gapped row, so its slide carries
        // its own gap and starts from nothing.
        let mut row = h_flex().gap_0p5();
        let island = island_frame(cx);
        if !agents.is_empty() {
            let open = self.panel == Some(Panel::ActivityAgents);
            let list = v_flex()
                .w(rems(22.))
                .p_1()
                .gap_px()
                .child(GroupLabel::new("Agents"))
                .children(agents.iter().enumerate().map(|(ix, agent)| {
                    let id = agent.id.clone();
                    let status = agent.status.to_string();
                    let tone = match agent.status {
                        ConversationSummaryStatus::Running => Tone::Info,
                        ConversationSummaryStatus::Waiting => Tone::Warning,
                        ConversationSummaryStatus::Failed => Tone::Destructive,
                        _ => Tone::Neutral,
                    };
                    ListItem::new(("activity-agent", ix), agent.title.clone())
                        .start(
                            Icon::new(IconName::Bot)
                                .size(IconSize::Small)
                                .color(TextColor::Muted),
                        )
                        .end(Badge::new(status).tone(tone))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_panel(window, cx);
                            this.store
                                .update(cx, |s, cx| s.open_conversation(id.clone(), cx));
                        }))
                }));
            row = row.child(
                Popover::new(
                    "activity-agents-popover",
                    PickerTrigger::new(
                        "activity-agents",
                        SharedString::from(format!(
                            "Agents: {agents_running} running, {} retained",
                            agents.len()
                        )),
                    )
                    .icon(IconName::Users)
                    .label(format!("Agents {}", count(agents_running, agents.len())))
                    .open(open)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_panel(Panel::ActivityAgents, window, cx)
                    })),
                )
                .placement(PopoverPlacement::AboveEnd)
                .when(open, |p| p.content(list))
                .on_dismiss(self.dismiss_handler(cx)),
            );
        }
        if !commands.is_empty() {
            let open = self.panel == Some(Panel::ActivityCommands);
            let list = v_flex()
                .w(rems(26.))
                .p_1()
                .gap_px()
                .child(GroupLabel::new("Commands"))
                .children(commands.iter().enumerate().map(|(ix, command)| {
                    let running = command.status == AsyncBashStatus::Running;
                    let bash_id = command.id.clone();
                    let status = match command.status {
                        AsyncBashStatus::Completed => match command.exit_code {
                            Some(0) | None => "done".to_string(),
                            Some(code) => format!("exit {code}"),
                        },
                        other => other.to_string().replace('_', " "),
                    };
                    let tone = match command.status {
                        AsyncBashStatus::Running => Tone::Info,
                        AsyncBashStatus::Completed if command.exit_code.unwrap_or(0) == 0 => {
                            Tone::Success
                        }
                        AsyncBashStatus::Cancelled => Tone::Neutral,
                        _ => Tone::Destructive,
                    };
                    h_flex()
                        .gap_2()
                        .px_2()
                        .h(ControlSize::Small.height())
                        .child(
                            Icon::new(IconName::Terminal)
                                .size(IconSize::Small)
                                .color(TextColor::Muted),
                        )
                        .child(
                            div().flex_1().min_w_0().child(
                                Label::new(command.command.clone())
                                    .role(TextRole::Code)
                                    .truncate(),
                            ),
                        )
                        .child(Badge::new(status).tone(tone))
                        .when(running, |el| {
                            el.child(
                                IconButton::new(
                                    ("activity-command-stop", ix),
                                    IconName::Square,
                                    "Stop command",
                                )
                                .size(ControlSize::Small)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let bash_id = bash_id.clone();
                                        this.store
                                            .update(cx, |s, cx| s.cancel_async_bash(bash_id, cx));
                                    },
                                )),
                            )
                        })
                }));
            row = row.child(
                Popover::new(
                    "activity-commands-popover",
                    PickerTrigger::new(
                        "activity-commands",
                        SharedString::from(format!(
                            "Commands: {} running, {} retained",
                            running_commands.len(),
                            commands.len()
                        )),
                    )
                    .icon(IconName::Terminal)
                    .label(format!(
                        "Commands {}",
                        count(running_commands.len(), commands.len())
                    ))
                    .open(open)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_panel(Panel::ActivityCommands, window, cx)
                    })),
                )
                .placement(PopoverPlacement::AboveEnd)
                .when(open, |p| p.content(list))
                .on_dismiss(self.dismiss_handler(cx)),
            );
        }
        let lead = !agents.is_empty() || !commands.is_empty();
        let island = island.when(lead, |el| el.child(row));
        let mut row = island;
        if self.latest_mounted
            && let Some((latest, _)) = &self.latest
        {
            let exited = cx.weak_entity();
            row = row.child(latest_segment(latest, latest_shown, lead, move |_, cx| {
                exited
                    .update(cx, |this, cx| {
                        this.latest_mounted = false;
                        cx.notify();
                    })
                    .ok();
            }));
        }
        Some(row.into_any_element())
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

/// The activity island's frame, above the composer's end.
pub(crate) fn island_frame(cx: &App) -> gpui::Div {
    let c = &cx.theme().colors;
    h_flex()
        .p_0p5()
        .rounded_md()
        .border_1()
        .border_color(c.border.default)
        .bg(c.surface.elevated)
}

/// The island's "Jump to latest" segment (the web's ghost `ArrowDown` icon
/// button with `transition:edge`). `lead`: it follows other segments. The
/// owner keeps rendering it after `shown` turns false, until `on_exited`.
pub(crate) fn latest_segment(
    latest: &Entity<LatestLink>,
    shown: bool,
    lead: bool,
    on_exited: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let latest = latest.downgrade();
    EdgeSlide::new("jump-to-latest-edge", shown)
        .lead(lead)
        .on_exited(on_exited)
        .child(
            IconButton::new("jump-to-latest", IconName::ArrowDown, "Jump to latest")
                .size(LATEST_SIZE)
                .icon_size(IconSize::Large)
                .on_click(move |_, _, cx| {
                    if let Some(latest) = latest.upgrade() {
                        latest.update(cx, |latest, cx| latest.jump(cx));
                    }
                }),
        )
}

/// "Jump to latest" matches the island's triggers (`PickerTrigger` is Large).
const LATEST_SIZE: ControlSize = ControlSize::Large;

type ExitedHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// An island segment that slides in from its edge and back out (the web's
/// `transition:edge`, Svelte's `slide` on the x axis): its width grows from
/// zero over the entrance, clipping the content, with the opacity of a
/// `Presence`. Reduced motion shows and hides it at once.
#[derive(IntoElement)]
struct EdgeSlide {
    id: ElementId,
    present: bool,
    /// Follows other segments: the island's gap is part of the slide.
    lead: bool,
    on_exited: Option<ExitedHandler>,
    child: Option<AnyElement>,
}

impl EdgeSlide {
    fn new(id: impl Into<ElementId>, present: bool) -> Self {
        Self {
            id: id.into(),
            present,
            lead: false,
            on_exited: None,
            child: None,
        }
    }

    fn lead(mut self, lead: bool) -> Self {
        self.lead = lead;
        self
    }

    fn on_exited(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_exited = Some(Rc::new(handler));
        self
    }

    fn child(mut self, child: impl IntoElement) -> Self {
        self.child = Some(child.into_any_element());
        self
    }
}

impl RenderOnce for EdgeSlide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| PresenceState::default());
        let now = cx.background_executor().now();
        let reduce_motion = cx.reduce_motion();
        let frame = state.update(cx, |state, _| {
            state.frame(
                now,
                self.present,
                true,
                MotionProfile::Standard,
                Duration::ZERO,
                reduce_motion,
            )
        });
        if frame.animating {
            window.request_animation_frame();
        }
        if frame.just_exited
            && let Some(handler) = self.on_exited
        {
            window.defer(cx, move |window, cx| handler(window, cx));
        }
        // The island's `gap_0p5` is 0.125 rem.
        let gap = if self.lead { 0.125 } else { 0. };
        let width = (LATEST_SIZE.height().0 + gap) * frame.opacity;
        h_flex()
            .id(self.id)
            .flex_none()
            .h(LATEST_SIZE.height())
            .w(rems(width))
            .overflow_hidden()
            .opacity(frame.opacity)
            .child(
                h_flex()
                    .flex_none()
                    .when(self.lead, |el| el.pl(rems(gap)))
                    .children(self.child),
            )
    }
}
