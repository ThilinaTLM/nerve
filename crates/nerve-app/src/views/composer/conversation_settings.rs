//! This conversation's own compaction and instructions: two buttons in the
//! context popover and their dialogs (the web's `ConversationContextActions`
//! and `ConversationSettingsDialogs`).

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, rems,
};
use nerve_client::Client;
use nerve_client::contracts::operations::{
    AgentConfigurationGet, AgentConfigurationSave, ConversationConfigure,
};
use nerve_ui::components::{
    Badge, ButtonLike, DialogShell, DialogSize, ModalLayer, ModalOptions, Select, Switch,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::Composer;
use crate::settings::general;

/// The most the daemon takes (`AGENT_PROFILE_INSTRUCTIONS_MAX_BYTES`).
pub(super) const INSTRUCTIONS_MAX_BYTES: usize = 16_384;

/// (value, label, detail) of `compactionProfileItems`.
pub(crate) const PROFILES: [(&str, &str, &str); 4] = [
    (
        "aggressive",
        "Aggressive",
        "Compact at 70% and retain about 10,000 recent tokens",
    ),
    (
        "balanced",
        "Balanced",
        "Compact at 80% and retain about 10,000 recent tokens",
    ),
    (
        "conservative",
        "Conservative",
        "Compact at 90% and retain about 10,000 recent tokens",
    ),
    (
        "custom",
        "Custom",
        "Choose the trigger; retains about 10,000 recent tokens",
    ),
];

fn percent_of(compaction: &Value) -> u64 {
    match compaction["profile"].as_str() {
        Some("aggressive") => 70,
        Some("conservative") => 90,
        Some("custom") => compaction["customTriggerPercent"].as_u64().unwrap_or(80),
        _ => 80,
    }
}

/// One line, e.g. `Balanced`, `Custom · 75%` or `Balanced · 400k`.
pub(super) fn compaction_summary(compaction: &Value) -> String {
    if compaction["auto"] != true {
        return "Off".into();
    }
    let profile = compaction["profile"].as_str().unwrap_or("");
    let mut parts = vec![
        PROFILES
            .iter()
            .find(|p| p.0 == profile)
            .map_or(profile, |p| p.1)
            .to_string(),
    ];
    if profile == "custom" {
        parts.push(format!("{}%", percent_of(compaction)));
    }
    if let Some(limit) = compaction["triggerTokenLimit"].as_u64() {
        parts.push(format!("{}k", limit as f64 / 1000.));
    }
    parts.join(" · ")
}

/// What the setting does.
pub(super) fn compaction_detail(compaction: &Value) -> String {
    if compaction["auto"] != true {
        return "Auto-compaction is off".into();
    }
    let percent = percent_of(compaction);
    let trigger = match compaction["triggerTokenLimit"].as_u64() {
        None => format!("{percent}%"),
        Some(limit) => format!(
            "{percent}% or {}, whichever comes first,",
            general::token_limit_text(Some(limit))
        ),
    };
    format!("Compact at {trigger} and retain about 10,000 recent tokens")
}

pub(super) fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.)
    }
}

/// The compaction a draft of the dialog describes, or what is wrong with it.
pub(super) fn compaction_draft(
    auto: bool,
    profile: &str,
    percent: &str,
    limit: &str,
) -> Result<Value, &'static str> {
    let percent = general::parse_percent(percent);
    let limit = general::parse_token_limit(limit);
    // With auto off the hidden fields keep what they can.
    if auto {
        if profile == "custom" && percent.is_none() {
            return Err("Compact at must be a whole number from 60 to 90.");
        }
        if limit.is_none() {
            return Err("Token limit must be a whole number from 20 to 10,000 (thousands).");
        }
    }
    Ok(json!({
        "auto": auto,
        "profile": profile,
        "customTriggerPercent": percent.unwrap_or(80),
        "triggerTokenLimit": limit.flatten(),
    }))
}

/// Empty or whitespace-only text clears the instructions.
pub(super) fn instructions_patch(text: &str) -> Value {
    if text.trim().is_empty() {
        Value::Null
    } else {
        Value::String(text.to_string())
    }
}

/// What the popover's two buttons show.
struct Shown {
    compaction: Option<Value>,
    overridden: bool,
    locked: bool,
    instructions: String,
    loaded: bool,
}

impl Composer {
    fn conversation_settings(&self, cx: &App) -> Option<(String, Shown)> {
        let id = self.conversation_id()?.to_string();
        let target = self.target.as_ref()?;
        let view = self.state.read(cx).view(target);
        let conversation = self.hub.read(cx).conversation(&id, cx);
        let conversation = conversation.as_ref().map(|c| c.read(cx));
        let shown = Shown {
            compaction: view
                .map(|v| v.resolution.settings["compaction"].clone())
                .filter(|c| c["auto"].is_boolean() && c["profile"].is_string()),
            overridden: view.is_some_and(|v| v.overrides.get("compaction").is_some()),
            locked: view.is_some_and(|v| v.resolution.locked_by("/compaction").is_some()),
            instructions: conversation
                .and_then(|c| c.instructions.clone())
                .unwrap_or_default(),
            loaded: conversation.is_some_and(|c| c.loaded),
        };
        Some((id, shown))
    }

    /// The buttons for the context popover's header; a draft has none.
    pub(super) fn conversation_setting_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some((id, shown)) = self.conversation_settings(cx) else {
            return Vec::new();
        };
        let dot = cx.theme().status(Tone::Brand).fg;
        let marked = move |icon: IconName, mark: bool| {
            div()
                .relative()
                .child(
                    Icon::new(icon)
                        .size(IconSize::Small)
                        .color(TextColor::Muted),
                )
                .when(mark, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(rems(-0.125))
                            .right(rems(-0.25))
                            .size(rems(0.375))
                            .rounded_full()
                            .bg(dot),
                    )
                })
        };
        let mut buttons = Vec::new();
        if self
            .target
            .as_ref()
            .and_then(|t| self.state.read(cx).view(t))
            .is_some_and(|v| v.child)
            && let Some(profile) = self
                .target
                .as_ref()
                .and_then(|t| self.state.read(cx).view(t))
                .and_then(|v| v.profile.clone())
        {
            buttons.push(Badge::new(profile).into_any_element());
        }

        let (label, tip): (String, String) = match &shown.compaction {
            Some(c) => (
                format!("Compaction: {}", compaction_summary(c)),
                format!(
                    "Compaction · {}\n{}\n{}\n{}",
                    if shown.overridden {
                        "Conversation"
                    } else {
                        "Inherited"
                    },
                    compaction_summary(c),
                    compaction_detail(c),
                    if shown.locked {
                        "Locked by the active profile"
                    } else {
                        "Click to change"
                    }
                ),
            ),
            None => ("Compaction".into(), "Compaction\nLoading…".into()),
        };
        let this = self.weak(cx);
        let conversation = id.clone();
        let current = shown.compaction.clone();
        let overridden = shown.overridden;
        buttons.push(
            ButtonLike::new("context-compaction", SharedString::from(label))
                .size(ControlSize::Small)
                .square()
                .tooltip(tip, None)
                .disabled(!shown.loaded || shown.locked || shown.compaction.is_none())
                .on_click(move |_, window, cx| {
                    let Some(current) = current.clone() else {
                        return;
                    };
                    let _ = this.update(cx, |this, cx| {
                        let client = this.hub.read(cx).client();
                        this.close_panel(window, cx);
                        CompactionDialog::open(
                            client,
                            conversation.clone(),
                            current,
                            overridden,
                            window,
                            cx,
                        );
                    });
                })
                .child(marked(IconName::Gauge, shown.overridden))
                .into_any_element(),
        );

        let trimmed = shown.instructions.trim().to_string();
        let tip = if trimmed.is_empty() {
            "Custom instructions\nNone\nClick to edit".to_string()
        } else {
            let preview: Vec<&str> = trimmed.lines().take(12).collect();
            format!(
                "Custom instructions · {}\n{}\nClick to edit",
                format_bytes(trimmed.len()),
                preview.join("\n")
            )
        };
        let this = self.weak(cx);
        let instructions = shown.instructions.clone();
        buttons.push(
            ButtonLike::new(
                "context-instructions",
                if trimmed.is_empty() {
                    "Custom instructions: none"
                } else {
                    "Custom instructions"
                },
            )
            .size(ControlSize::Small)
            .square()
            .tooltip(tip, None)
            .disabled(!shown.loaded)
            .on_click(move |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.close_panel(window, cx);
                    InstructionsDialog::open(
                        this.hub.clone(),
                        id.clone(),
                        instructions.clone(),
                        window,
                        cx,
                    );
                });
            })
            .child(marked(IconName::FileText, !trimmed.is_empty()))
            .into_any_element(),
        );
        buttons
    }
}

fn number_input(
    name: &'static str,
    placeholder: &'static str,
    text: String,
    cx: &mut App,
) -> Entity<TextArea> {
    let input = cx.new(|cx| {
        TextArea::new(cx)
            .single_line(true)
            .placeholder(placeholder)
            .accessible_name(name)
            .tab_stop()
    });
    input.update(cx, |input, cx| input.set_text(text, cx));
    input
}

struct CompactionDialog {
    client: Client,
    conversation: String,
    /// The compaction the dialog opened with.
    current: Value,
    overridden: bool,
    auto: bool,
    profile: String,
    percent: Entity<TextArea>,
    limit: Entity<TextArea>,
    /// The document's revision and digest, once read.
    version: Option<(u64, String)>,
    saving: bool,
    failure: Option<SharedString>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl CompactionDialog {
    fn open(
        client: Client,
        conversation: String,
        current: Value,
        overridden: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx: &mut Context<Self>| {
            let percent = number_input(
                "Compact at (%)",
                "",
                current["customTriggerPercent"]
                    .as_u64()
                    .unwrap_or(80)
                    .to_string(),
                cx,
            );
            let limit = number_input(
                "Or at (thousand tokens)",
                "No limit",
                general::token_limit_input(current["triggerTokenLimit"].as_u64()),
                cx,
            );
            let subscriptions = [&percent, &limit]
                .map(|input| cx.subscribe(input, |_, _, _: &TextAreaEvent, cx| cx.notify()))
                .into();
            let mut this = Self {
                client,
                conversation,
                auto: current["auto"] == true,
                profile: current["profile"].as_str().unwrap_or("balanced").into(),
                current,
                overridden,
                percent,
                limit,
                version: None,
                saving: false,
                failure: None,
                focus: cx.focus_handle(),
                _subscriptions: subscriptions,
            };
            this.read_version(cx);
            this
        });
        let options = ModalOptions {
            keep_on_outside_click: true,
            ..Default::default()
        };
        ModalLayer::open(view, options, window, cx);
    }

    fn scope(&self) -> Value {
        json!({ "scope": "conversation", "conversationId": self.conversation })
    }

    fn read_version(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let params = json!({ "scope": self.scope() });
        cx.spawn(async move |this, cx| {
            let result = client.request_json::<AgentConfigurationGet>(params).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(doc) if doc["status"] == "available" => {
                        this.version = Some((
                            doc["source"]["revision"].as_u64().unwrap_or(0),
                            doc["source"]["digest"]
                                .as_str()
                                .unwrap_or("missing")
                                .to_string(),
                        ));
                    }
                    Ok(_) => {
                        this.failure =
                            Some("Configuration unavailable. Refresh and try again.".into())
                    }
                    Err(e) => this.failure = Some(e.to_string().into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn draft(&self, cx: &App) -> Result<Value, &'static str> {
        compaction_draft(
            self.auto,
            &self.profile,
            self.percent.read(cx).text(),
            self.limit.read(cx).text(),
        )
    }

    /// `None` resets to the inherited value.
    fn save(&mut self, value: Option<Value>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((revision, digest)) = self.version.clone() else {
            self.failure = Some("Configuration unavailable. Refresh and try again.".into());
            return cx.notify();
        };
        let (changes, resets) = match value {
            Some(value) => (json!({ "compaction": value }), Vec::new()),
            None => (json!({}), vec!["/overrides/compaction"]),
        };
        let params = json!({
            "scope": self.scope(),
            "expectedRevision": revision,
            "expectedDigest": digest,
            "changes": changes,
            "resets": resets,
        });
        self.saving = true;
        self.failure = None;
        cx.notify();
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = client.request_json::<AgentConfigurationSave>(params).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match result {
                    Ok(value) if value["status"] == "saved" => ModalLayer::close(window, cx),
                    Ok(value) => {
                        this.failure = Some(
                            format!(
                                "Configuration {}. Refresh and try again.",
                                value["status"].as_str().unwrap_or("not saved")
                            )
                            .into(),
                        );
                        this.read_version(cx);
                    }
                    Err(e) => {
                        this.failure = Some(e.to_string().into());
                        this.read_version(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Focusable for CompactionDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for CompactionDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let draft = self.draft(cx);
        let changed = draft.as_ref().is_ok_and(|d| {
            [
                "auto",
                "profile",
                "customTriggerPercent",
                "triggerTokenLimit",
            ]
            .iter()
            .any(|key| d[*key] != self.current[*key])
        });
        let this = cx.entity();
        let toggle = this.clone();
        let choose = this.clone();
        let auto = Switch::new("conversation-compaction-auto", "Auto-compact", self.auto)
            .disabled(self.saving)
            .on_toggle(move |on, _, cx| {
                toggle.update(cx, |this, cx| {
                    this.auto = on;
                    cx.notify();
                })
            });
        let mut body = DialogShell::new(
            "conversation-compaction",
            &self.focus,
            "Compaction for this conversation",
        )
        .description(
            "Applies to this conversation only; it inherits the project or user setting until you change it.",
        )
        .size(DialogSize::Small)
        .child(
            h_flex()
                .justify_between()
                .gap_3()
                .child(Label::new("Auto-compact"))
                .child(auto),
        );
        if self.auto {
            let mut select = Select::new(
                "conversation-compaction-profile",
                "Compaction profile",
                PROFILES
                    .iter()
                    .map(|(value, label, _)| ((*value).into(), (*label).into()))
                    .collect(),
                self.profile.clone(),
            )
            .full_width()
            .disabled(self.saving)
            .on_change(move |value, _, cx| {
                choose.update(cx, |this, cx| {
                    this.profile = value.to_string();
                    cx.notify();
                })
            });
            for (value, _, detail) in PROFILES {
                select = select.detail(value, detail);
            }
            body = body.child(select);
            if self.profile == "custom" {
                body = body.child(TextInput::new(&self.percent).label("Compact at (%)"));
            }
            body = body.child(
                TextInput::new(&self.limit)
                    .label("Or at (thousand tokens)")
                    .hint(
                        "Whichever comes first; for example 400 compacts a 1M-token model at 400k.",
                    ),
            );
        }
        for problem in draft
            .as_ref()
            .err()
            .map(|e| SharedString::from(*e))
            .into_iter()
            .chain(self.failure.clone())
        {
            body = body.child(Label::new(problem).color(Tone::Destructive));
        }
        if self.overridden {
            let this = this.clone();
            body = body.footer(
                Button::new("compaction-inherit", "Use inherited")
                    .disabled(self.saving)
                    .on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| this.save(None, window, cx))
                    }),
            );
        }
        let value = draft.ok().filter(|_| changed);
        body.footer(
            Button::new("compaction-cancel", "Cancel")
                .disabled(self.saving)
                .on_click(|_, window, cx| ModalLayer::close(window, cx)),
        )
        .footer(
            Button::new("compaction-save", "Save")
                .style(ButtonStyle::Filled)
                .disabled(self.saving || value.is_none())
                .on_click(move |_, window, cx| {
                    if let Some(value) = value.clone() {
                        this.update(cx, |this, cx| this.save(Some(value), window, cx))
                    }
                }),
        )
    }
}

struct InstructionsDialog {
    hub: Entity<crate::hub::Hub>,
    conversation: String,
    text: Entity<TextArea>,
    /// The conversation had instructions to clear.
    had: bool,
    saving: bool,
    failure: Option<SharedString>,
    focus: FocusHandle,
    _subscription: Subscription,
}

impl InstructionsDialog {
    fn open(
        hub: Entity<crate::hub::Hub>,
        conversation: String,
        current: String,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx: &mut Context<Self>| {
            let had = !current.is_empty();
            let text = cx.new(|cx| {
                TextArea::new(cx)
                    .placeholder("Markdown added to the system prompt.")
                    .accessible_name("Instructions")
                    .tab_stop()
            });
            text.update(cx, |text, cx| text.set_text(current, cx));
            let subscription = cx.subscribe(&text, |_, _, _: &TextAreaEvent, cx| cx.notify());
            Self {
                hub,
                conversation,
                text,
                had,
                saving: false,
                failure: None,
                focus: cx.focus_handle(),
                _subscription: subscription,
            }
        });
        let options = ModalOptions {
            keep_on_outside_click: true,
            ..Default::default()
        };
        ModalLayer::open(view, options, window, cx);
    }

    fn save(&mut self, instructions: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.saving = true;
        self.failure = None;
        cx.notify();
        let client = self.hub.read(cx).client();
        let params = json!({
            "conversationId": self.conversation,
            "patch": { "instructions": instructions },
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = client.request_json::<ConversationConfigure>(params).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match result {
                    Ok(_) => {
                        let id = this.conversation.clone();
                        let saved = instructions.as_str().map(str::to_string);
                        this.hub
                            .update(cx, |hub, cx| hub.set_instructions(&id, saved, cx));
                        ModalLayer::close(window, cx);
                    }
                    Err(e) => this.failure = Some(e.to_string().into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Focusable for InstructionsDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for InstructionsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let bytes = self.text.read(cx).text().len();
        let over = bytes > INSTRUCTIONS_MAX_BYTES;
        let (clear, save) = (cx.entity(), cx.entity());
        let mut body = DialogShell::new(
            "conversation-instructions",
            &self.focus,
            "Instructions for this conversation",
        )
        .description("Added to the system prompt from the next turn.")
        .child(TextInput::new(&self.text).min_lines(8.).max_lines(16.))
        .child(
            h_flex().justify_end().child(
                Label::new(format!(
                    "{} / {}",
                    format_bytes(bytes),
                    format_bytes(INSTRUCTIONS_MAX_BYTES)
                ))
                .color(if over {
                    TextColor::from(Tone::Destructive)
                } else {
                    TextColor::Muted
                }),
            ),
        );
        if let Some(failure) = self.failure.clone() {
            body = body.child(Label::new(failure).color(Tone::Destructive));
        }
        body.footer(
            Button::new("instructions-clear", "Clear")
                .disabled(self.saving || !self.had)
                .on_click(move |_, window, cx| {
                    clear.update(cx, |this, cx| this.save(Value::Null, window, cx))
                }),
        )
        .footer(
            Button::new("instructions-cancel", "Cancel")
                .disabled(self.saving)
                .on_click(|_, window, cx| ModalLayer::close(window, cx)),
        )
        .footer(
            Button::new("instructions-save", "Save")
                .style(ButtonStyle::Filled)
                .disabled(self.saving || over)
                .on_click(move |_, window, cx| {
                    save.update(cx, |this, cx| {
                        let patch = instructions_patch(this.text.read(cx).text());
                        this.save(patch, window, cx)
                    })
                }),
        )
    }
}

#[cfg(test)]
#[path = "tests/conversation_settings.rs"]
mod tests;
