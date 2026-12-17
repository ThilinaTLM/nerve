//! Around the editor: prompt suggestion chips and the Agents / Commands
//! activity chips above it, queued prompts, the context usage badge and the
//! microphone.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    Styled, Window, div, prelude::FluentBuilder, px, rems,
};
use nerve_client::contracts::{AsyncBashStatus, ConversationSummaryStatus, QueuedInputContent};
use nerve_ui::prelude::*;

use super::{Composer, Panel, Voice};
use crate::transcript::ContextTokens;

fn suggestion_icon(name: &str) -> IconName {
    match name {
        "create-pr" | "create-pull-request" | "open-pr" => IconName::GitPullRequest,
        "commit" | "commit-changes" => IconName::GitCommit,
        "review" | "review-changes" => IconName::Eye,
        "fix-checks" | "fix-ci" => IconName::Wrench,
        _ => IconName::Lightbulb,
    }
}

fn format_tokens(tokens: u64) -> String {
    match tokens {
        t if t >= 1_000_000 => format!("{:.1}M", t as f64 / 1_000_000.0),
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

    /// "Agents N" and "Commands N" with their lists.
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
        if agents.is_empty() && commands.is_empty() {
            return None;
        }
        let c = cx.theme().colors.clone();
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

        let mut row = h_flex()
            .gap_0p5()
            .p_0p5()
            .rounded_md()
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.elevated);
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

        let meter = |fraction: f64| {
            div()
                .w_full()
                .h(px(6.))
                .rounded_full()
                .bg(c.element.background)
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(tone_color)
                        .w(gpui::relative(fraction.clamp(0.0, 1.0) as f32)),
                )
        };
        let row = |label: &str, value: String| {
            h_flex()
                .gap_2()
                .child(Label::new(label.to_string()).color(TextColor::Muted))
                .child(div().flex_1())
                .child(Label::new(value).role(TextRole::Code))
        };
        let panel = v_flex()
            .w(rems(20.))
            .p_3()
            .gap_2()
            .child(Label::new("Context").weight(gpui::FontWeight::SEMIBOLD))
            .child(
                Label::new(title.clone())
                    .role(TextRole::Caption)
                    .color(TextColor::Muted),
            )
            .child(meter(percent.unwrap_or(0.0) / 100.0))
            .when_some(auto_compact, |el, at| {
                el.child(
                    Label::new(format!("Compacts automatically at {at:.0}%"))
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
            })
            .when_some(usage, |el, usage| {
                el.child(GroupLabel::new("Token usage"))
                    .child(row("Input", format_tokens(usage.total.input as u64)))
                    .child(row(
                        "Cached input",
                        format_tokens(usage.total.cache_read as u64),
                    ))
                    .child(row("Output", format_tokens(usage.total.output as u64)))
                    .when(usage.subagent_count > 0, |el| {
                        el.child(row(
                            &format!("Sub-agents ({})", usage.subagent_count),
                            format_tokens(usage.subagents.total_tokens as u64),
                        ))
                    })
                    .child(row("Cost", format!("${:.2}", usage.total.cost)))
            })
            .child(
                Button::new(
                    "context-compact",
                    if compacting {
                        "Compacting…"
                    } else {
                        "Compact context"
                    },
                )
                .icon(IconName::Minimize2)
                .style(ButtonStyle::Outlined)
                .disabled(compacting || busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let id = id.clone();
                    this.store.update(cx, |s, cx| s.compact(id, cx));
                    this.close_panel(window, cx);
                })),
            );
        let trigger = PickerTrigger::new("composer-context", SharedString::from(title))
            .icon(IconName::Gauge)
            .label(label)
            .open(open)
            .on_click(
                cx.listener(|this, _, window, cx| this.toggle_panel(Panel::Context, window, cx)),
            );
        Some(
            Popover::new("context-popover", trigger)
                .placement(PopoverPlacement::AboveEnd)
                .when(open, |p| p.content(panel))
                .on_dismiss(self.dismiss_handler(cx))
                .into_any_element(),
        )
    }

    /// Record a voice prompt; right-click cancels.
    pub(super) fn render_mic(&mut self, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let (icon, name, style) = match &self.voice {
            Voice::Idle => (IconName::Mic, "Record voice prompt", ButtonStyle::Ghost),
            Voice::Recording { .. } => (
                IconName::Mic,
                "Stop recording; right-click to cancel",
                ButtonStyle::Tinted(Tone::Destructive),
            ),
            Voice::Transcribing { .. } => (IconName::X, "Cancel transcription", ButtonStyle::Ghost),
        };
        let (level, elapsed) = match &self.voice {
            Voice::Recording { recorder, .. } => (Some(recorder.level()), Some(recorder.elapsed())),
            _ => (None, None),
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
                    .disabled(!enabled && matches!(self.voice, Voice::Idle))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_recording(cx))),
            )
            .when_some(elapsed, |el, elapsed| {
                let secs = elapsed.as_secs();
                el.child(
                    Label::new(format!("{}:{:02}", secs / 60, secs % 60))
                        .role(TextRole::Caption)
                        .color(Tone::Destructive),
                )
            })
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
