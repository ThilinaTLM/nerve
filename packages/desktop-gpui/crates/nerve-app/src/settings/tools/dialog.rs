//! "Configure <tool>" (the web's `ToolConfigDialog` and `ToolConfigForm`):
//! one layer's settings of a tool, saved as its whole payload.

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, SharedString, Styled, Window, div,
};
use nerve_ui::components::{
    DialogShell, DialogSize, ModalLayer, ModalOptions, SegmentOption, SegmentedControl, Select,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::model::{ToolRow, whole_seconds};
use crate::settings::layered::Layer;

const DEFAULT_AFTER_SECONDS: &str = "120";
const DEFAULT_TIMEOUT_SECONDS: &str = "900";

pub struct ToolDialogInput {
    pub tool: &'static ToolRow,
    /// A project is open: the dialog asks which layer the change applies to.
    pub layered: bool,
    pub locked: bool,
    /// The effective payload at User and in the project.
    pub user: Value,
    pub project: Value,
    /// (name, label) of the profiles a main agent can use.
    pub profiles: Vec<(String, String)>,
}

type OnSave = Rc<dyn Fn(Layer, Value, &mut App)>;

struct ToolDialog {
    focus: FocusHandle,
    input: ToolDialogInput,
    layer: Layer,
    /// The payload being edited; the form's fields are read on top of it.
    draft: Value,
    auto: bool,
    profile: String,
    after: Entity<TextArea>,
    timeout: Entity<TextArea>,
    shell: Entity<TextArea>,
    python: Entity<TextArea>,
    on_save: OnSave,
}

impl Focusable for ToolDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Opens the dialog; `on_save` gets the layer chosen and the new payload.
pub fn open(
    input: ToolDialogInput,
    on_save: impl Fn(Layer, Value, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx: &mut Context<ToolDialog>| {
        let mut field = |name: &'static str, placeholder: &'static str| {
            let input = cx.new(|cx| {
                TextArea::new(cx)
                    .single_line(true)
                    .placeholder(placeholder)
                    .accessible_name(name)
                    .tab_stop()
            });
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
            input
        };
        let after = field("Background after seconds", "");
        let timeout = field("Maximum timeout seconds", "");
        let shell = field("Shell path", "Default shell");
        let python = field("Python executable path", "Auto-detect");
        let mut this = ToolDialog {
            focus: cx.focus_handle(),
            input,
            layer: Layer::User,
            draft: Value::Null,
            auto: false,
            profile: String::new(),
            after,
            timeout,
            shell,
            python,
            on_save: Rc::new(on_save),
        };
        this.load(Layer::User, cx);
        this
    });
    ModalLayer::open(
        view.clone(),
        ModalOptions {
            keep_on_outside_click: true,
            on_close: None,
        },
        window,
        cx,
    );
    let focus = view.read(cx).focus.clone();
    window.focus(&focus, cx);
}

impl ToolDialog {
    /// Seeds the form with a layer's effective payload.
    fn load(&mut self, layer: Layer, cx: &mut Context<Self>) {
        self.layer = layer;
        self.draft = match layer {
            Layer::User => self.input.user.clone(),
            Layer::Project => self.input.project.clone(),
        };
        let settings = &self.draft["settings"];
        let auto = &settings["autoPromotion"];
        let auto_on = auto["enabled"].as_bool().unwrap_or(true);
        let seconds = |ms: &Value, default: &str| {
            ms.as_u64()
                .map_or_else(|| default.to_string(), |ms| (ms / 1000).to_string())
        };
        let text = |value: &Value| value.as_str().unwrap_or("").to_string();
        let values = [
            (
                &self.after,
                seconds(&auto["afterMs"], DEFAULT_AFTER_SECONDS),
            ),
            (
                &self.timeout,
                seconds(&settings["maxTimeoutMs"], DEFAULT_TIMEOUT_SECONDS),
            ),
            (&self.shell, text(&settings["shellPath"])),
            (&self.python, text(&settings["interpreterPath"])),
        ];
        self.profile = text(&settings["approvalProfile"]);
        for (input, value) in values {
            input.update(cx, |input, cx| input.set_text(value, cx));
        }
        self.set_auto(auto_on, cx);
    }

    /// The delay is only read while calls are backgrounded.
    fn set_auto(&mut self, on: bool, cx: &mut Context<Self>) {
        self.auto = on;
        self.after
            .update(cx, |input, cx| input.set_disabled(!on, cx));
        cx.notify();
    }

    fn after_ms(&self, cx: &App) -> Option<u64> {
        whole_seconds(self.after.read(cx).text(), 86_400).map(|s| s * 1000)
    }

    fn timeout_ms(&self, cx: &App) -> Option<u64> {
        whole_seconds(self.timeout.read(cx).text(), 3600).map(|s| s * 1000)
    }

    fn valid(&self, cx: &App) -> bool {
        match self.input.tool.id {
            "bash" => {
                if self.auto {
                    self.after_ms(cx).is_some()
                } else {
                    self.timeout_ms(cx).is_some()
                }
            }
            "plan_present" => !self.profile.is_empty(),
            _ => true,
        }
    }

    /// The draft with the form's fields; an emptied path is removed.
    fn payload(&self, cx: &App) -> Value {
        let mut payload = if self.draft.is_object() {
            self.draft.clone()
        } else {
            json!({})
        };
        let mut settings = payload["settings"].as_object().cloned().unwrap_or_default();
        let path = |input: &Entity<TextArea>| input.read(cx).text().trim().to_string();
        let mut set_path = |key: &str, value: String| {
            if value.is_empty() {
                settings.remove(key);
            } else {
                settings.insert(key.into(), value.into());
            }
        };
        match self.input.tool.id {
            "bash" => {
                set_path("shellPath", path(&self.shell));
                if let Some(after) = self.after_ms(cx) {
                    settings.insert(
                        "autoPromotion".into(),
                        json!({ "enabled": self.auto, "afterMs": after }),
                    );
                }
                if !self.auto
                    && let Some(timeout) = self.timeout_ms(cx)
                {
                    settings.insert("maxTimeoutMs".into(), timeout.into());
                }
            }
            "python_exec" => set_path("interpreterPath", path(&self.python)),
            "plan_present" => {
                settings.insert("approvalProfile".into(), self.profile.clone().into());
            }
            _ => {}
        }
        payload["settings"] = Value::Object(settings);
        payload
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.valid(cx) {
            return;
        }
        let (layer, payload, on_save) = (self.layer, self.payload(cx), self.on_save.clone());
        window.defer(cx, move |window, cx| {
            ModalLayer::close(window, cx);
            on_save(layer, payload, cx);
        });
    }

    fn form(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted = cx.theme().colors.text.muted;
        let danger = cx.theme().status(Tone::Destructive).fg;
        let note = move |text: &'static str| div().text_color(muted).child(text);
        let error = move |text: &'static str| div().text_color(danger).child(text);
        let field = |label: &'static str| v_flex().gap_1p5().child(label);
        let number = |input: &Entity<TextArea>| {
            h_flex()
                .gap_2()
                .child(div().flex_1().min_w_0().child(TextInput::new(input)))
                .child(note("seconds"))
        };
        let mut body = Vec::new();
        match self.input.tool.id {
            "bash" => {
                let this = cx.weak_entity();
                let toggle = Switch::new(
                    "tool-bash-auto",
                    "Enable automatic backgrounding",
                    self.auto,
                )
                .hide_label()
                .on_toggle(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| this.set_auto(on, cx));
                });
                body.push(
                    h_flex()
                        .justify_between()
                        .gap_4()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child("Automatic backgrounding")
                                .child(note(
                                    "Promote calls still running after the delay to a \
                                     background run.",
                                )),
                        )
                        .child(toggle)
                        .into_any_element(),
                );
                body.push(
                    field("Background after")
                        .child(number(&self.after))
                        .when(self.auto && self.after_ms(cx).is_none(), |el| {
                            el.child(error("Enter a whole number from 1 to 86,400."))
                        })
                        .into_any_element(),
                );
                if !self.auto {
                    body.push(
                        field("Maximum timeout")
                            .child(note(
                                "Agent calls must set a timeout up to this limit; your own \
                                 commands use it as their timeout.",
                            ))
                            .child(number(&self.timeout))
                            .when(self.timeout_ms(cx).is_none(), |el| {
                                el.child(error("Enter a whole number from 1 to 3,600."))
                            })
                            .into_any_element(),
                    );
                }
                body.push(
                    field("Shell")
                        .child(TextInput::new(&self.shell))
                        .into_any_element(),
                );
            }
            "python_exec" => body.push(
                field("Python executable")
                    .child(TextInput::new(&self.python))
                    .child(note(
                        "Leave empty to auto-detect from the project and system PATH.",
                    ))
                    .into_any_element(),
            ),
            "plan_present" => {
                let this = cx.weak_entity();
                let options = self
                    .input
                    .profiles
                    .iter()
                    .map(|(name, label)| (name.clone().into(), label.clone().into()))
                    .collect();
                let select = Select::new(
                    "tool-approval-profile",
                    "Profile after plan approval",
                    options,
                    self.profile.clone(),
                )
                .placeholder("Choose a profile")
                .full_width()
                .on_change(move |value: &SharedString, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.profile = value.to_string();
                        cx.notify();
                    });
                });
                body.push(
                    field("After approval switch to")
                        .child(select)
                        .child(note(
                            "Chosen when the plan is presented, so editing this while you \
                             review it does not change where approval goes.",
                        ))
                        .into_any_element(),
                );
            }
            _ => body.push(note("Nothing to configure.").into_any_element()),
        }
        body
    }
}

impl Render for ToolDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().colors.text.muted;
        let layer = self.input.layered.then(|| {
            let this = cx.weak_entity();
            let control = SegmentedControl::new("tool-layer", "Applies to")
                .options([
                    SegmentOption::new("user", "User"),
                    SegmentOption::new("project", "Project").disabled(self.input.locked),
                ])
                .selected(Some(match self.layer {
                    Layer::User => "user",
                    Layer::Project => "project",
                }))
                .on_select(move |value: &SharedString, _, cx| {
                    let layer = if value.as_ref() == "project" {
                        Layer::Project
                    } else {
                        Layer::User
                    };
                    let _ = this.update(cx, |this, cx| this.load(layer, cx));
                });
            h_flex()
                .gap_2()
                .text_color(muted)
                .child("Applies to")
                .child(control)
        });
        let auto_detect = (self.input.tool.id == "python_exec").then(|| {
            let python = self.python.clone();
            Button::new("tool-auto-detect", "Use auto-detect")
                .style(ButtonStyle::Outlined)
                .on_click(move |_, _, cx| python.update(cx, |input, cx| input.set_text("", cx)))
        });
        let this = cx.weak_entity();
        let form = v_flex().gap_4().children(layer).children(self.form(cx));
        let title = format!("Configure {}", self.input.tool.label);
        let mut shell = DialogShell::new("tool-config-dialog", &self.focus, title)
            .size(DialogSize::Default)
            .child(form);
        if !self.input.layered {
            shell = shell.description("Applies to every project unless it changes this.");
        }
        if let Some(button) = auto_detect {
            shell = shell.footer(button);
        }
        shell
            .footer(
                Button::new("tool-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("tool-save", "Save")
                    .style(ButtonStyle::Solid)
                    .disabled(!self.valid(cx))
                    .on_click(move |_, window, cx| {
                        let _ = this.update(cx, |this, cx| this.save(window, cx));
                    }),
            )
    }
}
