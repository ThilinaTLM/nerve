//! The composer's context badge and popover (`ContextProgressBadge.svelte`):
//! the context window meter, the conversation's recorded token usage and its
//! session details, plus the buttons that copy the session details and open
//! the next request's system prompt or tool definitions.

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, Context, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px, rems,
};
use nerve_client::contracts::operations::ConversationPreviewSystemPrompt;
use nerve_client::contracts::{CompactionOperationStatus, InputSource, Project};
use nerve_ui::prelude::*;
use serde_json::json;

use nerve_ui::components::{Confirm, ConfirmDialog};

use super::Panel;
use crate::composer::settings::auto_compaction_threshold;
use crate::composer::state::Target;
use crate::files::paths::join_native;
use crate::tabs::PreviewSection;
use crate::transcript::ContextTokens;
use crate::views::composer::Composer;
use crate::views::request_preview::request_preview_tab;

/// Token counts as the web's context panel shows them: `818`, `4.5k`,
/// `39k`, `1.0M`.
fn format_tokens(tokens: u64) -> String {
    match tokens {
        t if t >= 10_000_000_000_000 => {
            format!("{}T", (t as f64 / 1_000_000_000_000.0).round() as u64)
        }
        t if t >= 1_000_000_000_000 => format!("{:.1}T", t as f64 / 1_000_000_000_000.0),
        t if t >= 10_000_000_000 => format!("{}B", (t as f64 / 1_000_000_000.0).round() as u64),
        t if t >= 1_000_000_000 => format!("{:.1}B", t as f64 / 1_000_000_000.0),
        t if t >= 10_000_000 => format!("{}M", (t as f64 / 1_000_000.0).round() as u64),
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

/// One labelled value in the session-details tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionField {
    label: &'static str,
    value: Option<String>,
    mono: bool,
}

fn conversation_data_path(data_dir: &str, conversation_id: &str) -> String {
    join_native(
        data_dir.trim_end_matches(['/', '\\']),
        &format!("conversations/{conversation_id}"),
    )
}

/// The session details the web's `sessionFields` shows: project, directory,
/// conversation, daemon and the conversation's data directory.
fn session_fields(
    project: Option<&Project>,
    conversation_id: Option<&str>,
    status: Option<(&str, &str)>,
) -> Vec<SessionField> {
    vec![
        SessionField {
            label: "Project",
            value: project.map(|p| p.name.clone()),
            mono: false,
        },
        SessionField {
            label: "Directory",
            value: project.map(|p| p.directory.clone()),
            mono: true,
        },
        SessionField {
            label: "Conversation",
            value: conversation_id.map(str::to_string),
            mono: true,
        },
        SessionField {
            label: "Daemon",
            value: status.map(|(daemon_id, _)| daemon_id.to_string()),
            mono: true,
        },
        SessionField {
            label: "Data",
            value: status
                .zip(conversation_id)
                .map(|((_, data_dir), id)| conversation_data_path(data_dir, id)),
            mono: true,
        },
    ]
}

fn session_fields_text(fields: &[SessionField]) -> String {
    fields
        .iter()
        .map(|field| format!("{}: {}", field.label, field.value.as_deref().unwrap_or("—")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The session-details hover card: a label/value list and the copy hint.
struct SessionTooltip {
    fields: Vec<SessionField>,
}

impl Render for SessionTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        Tooltip::surface(cx)
            .px_2()
            .py_1p5()
            .gap_1()
            .text_role(TextRole::Caption)
            .text_color(c.text.default)
            .children(self.fields.iter().map(|field| {
                h_flex()
                    .items_start()
                    .gap_4()
                    .child(
                        div()
                            .flex_none()
                            .text_color(c.text.muted)
                            .child(field.label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(field.mono, |el| el.font_mono())
                            .child(field.value.clone().unwrap_or_else(|| "—".to_string())),
                    )
            }))
            .child(
                div()
                    .pt_0p5()
                    .text_color(c.text.muted)
                    .child("Click to copy all session details"),
            )
    }
}

/// What the Compact button does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompactButton {
    /// Compacts at once, after a confirmation.
    Now,
    /// Compacts at the run's next step boundary. No confirmation: it can be
    /// cancelled until then.
    Schedule,
    /// The same, after the step that answers the prompts queued by now.
    ScheduleAfterPrompts,
    CancelScheduled,
    Compacting,
    /// All of the history is recent enough to keep.
    Nothing,
}

impl CompactButton {
    /// `compactable`: the server's answer for the idle conversation, if it is known.
    fn of(
        compaction: Option<CompactionOperationStatus>,
        busy: bool,
        prompts: bool,
        compactable: Option<bool>,
    ) -> Self {
        match compaction {
            Some(CompactionOperationStatus::Queued) => Self::CancelScheduled,
            Some(CompactionOperationStatus::Running | CompactionOperationStatus::Stopping) => {
                Self::Compacting
            }
            _ if busy && prompts => Self::ScheduleAfterPrompts,
            // By the time it runs there may be something.
            _ if busy => Self::Schedule,
            _ if compactable == Some(false) => Self::Nothing,
            _ => Self::Now,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Now => "Compact context",
            Self::Schedule => "Compact after this step",
            Self::ScheduleAfterPrompts => "Compact after queued prompts",
            Self::CancelScheduled => "Cancel scheduled compaction",
            Self::Compacting => "Compacting…",
            Self::Nothing => "Nothing to compact yet",
        }
    }
}

impl Composer {
    /// Compaction rewrites what the model sees, so it asks first.
    fn confirm_compaction(&self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        ConfirmDialog::open(
            Confirm {
                title: "Compact conversation".into(),
                description: Some(
                    "This summarizes earlier messages to reduce context size. The full history \
                     stays available in the branch tree."
                        .into(),
                ),
                confirm_label: "Compact context".into(),
                destructive: false,
            },
            move |_, cx| hub.update(cx, |s, cx| s.compact(id.clone(), cx)),
            window,
            cx,
        );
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
        let hub = self.hub.read(cx);
        let connected = hub.is_connected(cx);
        let context: Option<ContextTokens> = id
            .as_deref()
            .and_then(|id| hub.conversation(id, cx))
            .and_then(|t| t.read(cx).context.clone());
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
        let auto_compact = view.and_then(|v| {
            window_size.and_then(|w| auto_compaction_threshold(&v.resolution.settings, w))
        });
        let usage = id.as_deref().and_then(|id| state.usage(id)).cloned();
        let prompts_queued = id
            .as_deref()
            .and_then(|id| hub.conversation(id, cx))
            .is_some_and(|c| {
                let queue = &c.read(cx).queue;
                queue.iter().any(|input| input.source == InputSource::User)
            });
        let compact = CompactButton::of(
            self.compaction(cx),
            hub.is_busy(cx),
            prompts_queued,
            usage.as_ref().and_then(|u| u.compactable),
        );
        let project_id = self.project_id(cx);
        let project = project_id.as_deref().and_then(|pid| hub.project(pid, cx));
        let status = hub
            .connection
            .read(cx)
            .status()
            .map(|s| (s.daemon_id.as_str(), s.data_dir.as_str()));
        let fields = session_fields(project, id.as_deref(), status);
        let fields_text = session_fields_text(&fields);
        let c = cx.theme().colors.clone();
        let tone_color = match percent {
            Some(p) if p > 90.0 => c.destructive.fg,
            Some(p) if p > 70.0 => c.warning.fg,
            _ => c.text.muted,
        };
        let meter_color = match percent {
            Some(p) if p > 70.0 => tone_color,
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
                .child(v_flex().gap_1().children(body))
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
        let compact_disabled =
            matches!(compact, CompactButton::Compacting | CompactButton::Nothing) || id.is_none();

        // Header actions: copy the session details, open the system prompt,
        // open the tool definitions (the web's `ConversationContextActions`
        // and request preview buttons; conversation settings come first).
        let weak = self.weak(cx);
        let session_button = {
            let this = weak.clone();
            let text = fields_text.clone();
            let copied = self.session_copied;
            let fields_for_tip = fields.clone();
            let tooltip = move |_: &mut Window, cx: &mut App| -> AnyView {
                cx.new(|_| SessionTooltip {
                    fields: fields_for_tip.clone(),
                })
                .into()
            };
            div()
                .id("context-session-tip")
                .flex_none()
                .tooltip(tooltip)
                .child(
                    ButtonLike::new("context-copy-session", "Copy session details")
                        .size(ControlSize::Small)
                        .square()
                        .on_click(move |_, _, cx| {
                            if text.is_empty() {
                                return;
                            }
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                            let _ = this.update(cx, |this, cx| {
                                this.session_copied = true;
                                this.session_copied_generation =
                                    this.session_copied_generation.wrapping_add(1);
                                let generation = this.session_copied_generation;
                                cx.notify();
                                cx.spawn(async move |this, cx| {
                                    cx.background_executor()
                                        .timer(Duration::from_millis(1200))
                                        .await;
                                    let _ = this.update(cx, |this, cx| {
                                        if this.session_copied_generation == generation {
                                            this.session_copied = false;
                                            cx.notify();
                                        }
                                    });
                                })
                                .detach();
                            });
                        })
                        .child(if copied {
                            Icon::new(IconName::ClipboardCheck)
                                .size(IconSize::Small)
                                .color(TextColor::Status(Tone::Success))
                                .into_any_element()
                        } else {
                            Icon::new(IconName::Clipboard)
                                .size(IconSize::Small)
                                .color(TextColor::Muted)
                                .into_any_element()
                        }),
                )
        };
        let preview_busy = self.preview_busy;
        let preview_disabled = preview_busy.is_some() || !connected;
        let preview_button = |section: PreviewSection,
                              id: &'static str,
                              icon: IconName,
                              label: &'static str,
                              tooltip: &'static str| {
            let this = weak.clone();
            let glyph = if preview_busy == Some(section) {
                Spinner::new()
                    .size(IconSize::Small)
                    .color(TextColor::Muted)
                    .into_any_element()
            } else {
                Icon::new(icon)
                    .size(IconSize::Small)
                    .color(TextColor::Muted)
                    .into_any_element()
            };
            ButtonLike::new(id, label)
                .size(ControlSize::Small)
                .square()
                .tooltip(tooltip, None)
                .disabled(preview_disabled)
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = this.update(cx, |this, cx| this.open_request_preview(section, cx));
                })
                .child(glyph)
        };
        let actions = h_flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .children(self.conversation_setting_buttons(cx))
            .child(session_button)
            .child(preview_button(
                PreviewSection::SystemPrompt,
                "context-preview-system-prompt",
                IconName::FileText,
                "Open system prompt",
                "Open the system prompt for the next request using current settings. Changes before sending may change it.",
            ))
            .child(preview_button(
                PreviewSection::Tools,
                "context-preview-tools",
                IconName::Wrench,
                "Open tool definitions",
                "Open the tool descriptions and parameter schemas for the next request using current settings. Changes before sending may change them.",
            ));

        let panel = v_flex()
            .w(nerve_ui::phone::panel_width(rems(20.)))
            .text_role(TextRole::Ui)
            .child(
                h_flex()
                    .min_h(rems(2.))
                    .items_center()
                    .gap_1()
                    .px_2p5()
                    .child(Label::new("Context").weight(FontWeight::MEDIUM))
                    .child(div().flex_1())
                    .child(actions),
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
                h_flex().w_full().p_1().child(
                    Button::new("context-compact", compact.label())
                        .full_width()
                        .icon(if compact == CompactButton::CancelScheduled {
                            IconName::X
                        } else {
                            IconName::FoldVertical
                        })
                        .disabled(compact_disabled)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let id = this.conversation_id().map(str::to_string);
                            this.close_panel(window, cx);
                            let Some(id) = id else {
                                return;
                            };
                            match compact {
                                CompactButton::Now => this.confirm_compaction(id, window, cx),
                                CompactButton::Schedule | CompactButton::ScheduleAfterPrompts => {
                                    this.hub.update(cx, |hub, cx| hub.compact(id, cx))
                                }
                                CompactButton::CancelScheduled => {
                                    this.hub.update(cx, |hub, cx| hub.cancel_compaction(id, cx))
                                }
                                CompactButton::Compacting | CompactButton::Nothing => {}
                            }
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

    /// Fetches the next request's system prompt and tool definitions for the
    /// current target and opens (or refreshes) the preview tab.
    fn open_request_preview(&mut self, section: PreviewSection, cx: &mut Context<Self>) {
        if self.preview_busy.is_some() {
            return;
        }
        let Some(target) = self.target.clone() else {
            return;
        };
        let Some(project_id) = self.project_id(cx) else {
            return;
        };
        let (source_id, params) = {
            let state = self.state.read(cx);
            match &target {
                Target::Conversation(id) => (id.clone(), json!({ "conversationId": id })),
                Target::Draft { id, project_id } => {
                    let launch = state.draft_launch(id, project_id);
                    let mut params = json!({
                        "projectId": project_id,
                        "overrides": launch.overrides,
                    });
                    if let Some((name, digest)) = launch.profile {
                        params["agentProfile"] = json!({ "name": name, "digest": digest });
                    }
                    (format!("pending:{id}"), params)
                }
            }
        };
        let client = self.hub.read(cx).client();
        let generation = self.preview_generation;
        self.preview_busy = Some(section);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = client
                .request_json::<ConversationPreviewSystemPrompt>(params)
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.preview_generation != generation {
                    return;
                }
                this.preview_busy = None;
                match result {
                    Ok(value) => {
                        let tab = request_preview_tab(source_id, project_id, section, &value);
                        this.hub
                            .update(cx, |hub, cx| hub.open_request_preview(tab, cx));
                        cx.notify();
                    }
                    Err(e) => {
                        this.error = Some(format!("Could not open the next request preview: {e}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "tests/context.rs"]
mod tests;
