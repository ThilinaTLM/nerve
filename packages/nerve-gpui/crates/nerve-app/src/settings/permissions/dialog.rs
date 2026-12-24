//! Add or edit one override rule as JSON (the web's `PermissionRuleDialog`).
//! Saving is refused until the rule is one the daemon accepts.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::{Callout, DialogShell, DialogSize, ModalLayer, ModalOptions};
use nerve_ui::prelude::*;
use serde_json::Value;

use super::rules::{self, Origin};
use super::state::Permissions;

pub struct RuleDialog {
    focus: FocusHandle,
    state: Entity<Permissions>,
    origin: Origin,
    rule_set: String,
    rule_set_name: String,
    /// The rule being edited; `None` adds one.
    rule_id: Option<String>,
    source: Entity<TextArea>,
    busy: bool,
    server_error: Option<String>,
    requirements: bool,
    _subscriptions: Vec<Subscription>,
}

impl RuleDialog {
    pub fn open(
        state: Entity<Permissions>,
        origin: Origin,
        rule_set: (String, String),
        rule: Option<Value>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self::new(state, origin, rule_set, rule, cx));
        ModalLayer::open(
            view.clone(),
            ModalOptions {
                keep_on_outside_click: true,
                on_close: None,
            },
            window,
            cx,
        );
        let source = view.read(cx).source.clone();
        window.focus(&source.focus_handle(cx), cx);
    }

    fn new(
        state: Entity<Permissions>,
        origin: Origin,
        (rule_set, rule_set_name): (String, String),
        rule: Option<Value>,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = match &rule {
            Some(rule) => rules::pretty(rule),
            None => state.read(cx).configuration().map_or_else(
                || rules::template(&[]),
                |c| rules::template(rules::overrides_for(c, origin, &rule_set)),
            ),
        };
        let source = cx.new(|cx| {
            let mut area = TextArea::new(cx).accessible_name("Rule JSON").tab_stop();
            area.set_text(text, cx);
            area
        });
        let subscriptions = vec![
            cx.observe(&source, |_, _, cx| cx.notify()),
            cx.observe(&state, |_, _, cx| cx.notify()),
        ];
        Self {
            focus: cx.focus_handle(),
            state,
            origin,
            rule_set,
            rule_set_name,
            rule_id: rule.and_then(|r| r["id"].as_str().map(str::to_string)),
            source,
            busy: false,
            server_error: None,
            requirements: false,
            _subscriptions: subscriptions,
        }
    }

    /// The rule as it would be sent, against the overlay as it is now.
    fn validation(&self, cx: &App) -> Result<Value, String> {
        let state = self.state.read(cx);
        let Some(configuration) = state.configuration() else {
            return Err("The permission rules are not loaded.".to_string());
        };
        let siblings: Vec<Value> = rules::overrides_for(configuration, self.origin, &self.rule_set)
            .iter()
            .filter(|rule| rule["id"].as_str() != self.rule_id.as_deref())
            .cloned()
            .collect();
        rules::validate(
            self.source.read(cx).text(),
            self.origin,
            &siblings,
            rules::rules_elsewhere(configuration, self.origin, &self.rule_set),
        )
    }

    fn format(&mut self, cx: &mut Context<Self>) {
        // Invalid input stays untouched; the validation explains it.
        if let Ok(value) = serde_json::from_str::<Value>(self.source.read(cx).text()) {
            self.source
                .update(cx, |area, cx| area.set_text(rules::pretty(&value), cx));
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(rule) = self.validation(cx) else {
            return;
        };
        if self.busy {
            return;
        }
        let task = self.state.update(cx, |state, cx| {
            state.save_rule(
                self.origin,
                &self.rule_set,
                rule,
                self.rule_id.as_deref(),
                cx,
            )
        });
        self.run(task, window, cx);
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.rule_id.clone().filter(|_| !self.busy) else {
            return;
        };
        let task = self.state.update(cx, |state, cx| {
            state.delete_rule(self.origin, &self.rule_set, &id, cx)
        });
        self.run(task, window, cx);
    }

    fn run(
        &mut self,
        task: gpui::Task<Result<(), String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        self.server_error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => ModalLayer::close(window, cx),
                    Err(error) => this.server_error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn guidance(&self) -> Vec<&'static str> {
        let mut lines = match self.origin {
            Origin::User => {
                vec!["Enforcement: overridable or guardrail. Guardrails can only prompt or deny."]
            }
            Origin::Project => vec![
                "Enforcement: overridable only. No allow rules targeting nerve_home or \
                 nerve_data roots.",
                "Trust: project rules apply only while the permission file is trusted.",
            ],
        };
        lines.push("ID: unique within this overlay.");
        lines.push("Priority: −1000 to 1000; unique within each enforcement class.");
        lines
    }
}

impl Focusable for RuleDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for RuleDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let validation = self.validation(cx);
        let invalid = validation.as_ref().err().cloned();
        let editing = self.rule_id.is_some();
        let level = match self.origin {
            Origin::User => "User overrides",
            Origin::Project => "Project overrides",
        };
        let title = format!(
            "{} {} rule",
            if editing { "Edit" } else { "Add" },
            self.origin.key()
        );
        let matches_everything = validation
            .as_ref()
            .is_ok_and(|rule| rule["when"].as_object().is_some_and(|w| w.is_empty()));
        let colors = cx.theme().colors.clone();
        let status = cx.theme().status(if invalid.is_some() {
            Tone::Destructive
        } else {
            Tone::Success
        });
        let toolbar = h_flex()
            .flex_wrap()
            .justify_between()
            .gap_x_3()
            .gap_y_1()
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_color(colors.text.muted).child("Rule JSON"))
                    .child(
                        h_flex()
                            .gap_1()
                            .text_color(status.fg)
                            .when(invalid.is_none(), |el| {
                                el.child(Icon::new(IconName::Check).size(IconSize::Small))
                            })
                            .child(if invalid.is_some() {
                                "Needs attention"
                            } else {
                                "Valid"
                            }),
                    ),
            )
            .child(
                Button::new("rule-format", "Format JSON")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Compact)
                    .on_click(cx.listener(|this, _, _, cx| this.format(cx))),
            );
        let error = invalid
            .clone()
            .or_else(|| self.server_error.clone())
            .map(|text| Callout::new("rule-error", Tone::Destructive, text));
        let requirements = v_flex()
            .gap_1()
            .child(
                // The button's padding is taken back, so its chevron starts
                // where the labels above do.
                h_flex().ml(rems(-0.375)).child(
                    Button::new("rule-requirements", "Rule requirements")
                        .icon(if self.requirements {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .style(ButtonStyle::Ghost)
                        .size(ControlSize::Compact)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.requirements = !this.requirements;
                            cx.notify();
                        })),
                ),
            )
            .when(self.requirements, |el| {
                el.children(
                    self.guidance()
                        .into_iter()
                        .map(|line| div().text_color(colors.text.muted).child(line)),
                )
            });
        DialogShell::new("permission-rule-dialog", &self.focus, title)
            .context(format!("{} · {level}", self.rule_set_name))
            .size(DialogSize::Medium)
            .child(toolbar)
            .child(
                div()
                    .font_mono()
                    .child(TextInput::new(&self.source).min_lines(16.).max_lines(16.)),
            )
            .children(error)
            .children(matches_everything.then(|| {
                Callout::new(
                    "rule-everything",
                    Tone::Warning,
                    "An empty “when” matches every request. Add conditions if this is not \
                     intentional.",
                )
            }))
            .child(requirements)
            .when(editing, |el| {
                el.footer(
                    div().mr_auto().child(
                        Button::new("rule-delete", "Delete rule")
                            .style(ButtonStyle::Destructive)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                    ),
                )
            })
            .footer(
                Button::new("rule-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("rule-save", if editing { "Save rule" } else { "Add rule" })
                    .style(ButtonStyle::Solid)
                    .disabled(self.busy || invalid.is_some())
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
    }
}
