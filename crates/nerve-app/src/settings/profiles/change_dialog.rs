//! Edits one change of a profile in a dialog (the web's `ProfileChangeDialog`
//! and `ProfileChangeEditor`): every choice is saved as it is made, with
//! Remove. Instructions and the number fields save when they lose focus; a
//! tool's full settings are behind Configure, which saves as a whole.

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Task, Window, div, rems,
};
use nerve_client::contracts::ModelInfo;
use nerve_ui::components::{
    ButtonLike, DialogShell, DialogSize, FormField, ModalLayer, ModalOptions, Picker, PickerEvent,
    PickerMode, SegmentOption, SegmentedControl, Switch,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::changes::{Draft, Mode, with_mode};
use super::page::ProfilesPage;
use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::composer::state::usable_models;
use crate::settings::general;
use crate::settings::tools::form::ToolForm;
use crate::settings::tools::model::ROWS;
use crate::views::model_picker::{model_name, model_of, model_sections, reasoning_footer};

/// The built-in rule sets in the order they are offered.
const BUILTIN_RULE_SETS: [&str; 5] = [
    "read_only",
    "planning",
    "baseline",
    "supervised",
    "autonomous",
];
/// (value, label, detail) of `compactionProfileItems`.
const COMPACTION: [(&str, &str, &str); 4] = [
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

struct Permission {
    id: String,
    name: String,
    detail: String,
}

/// Everything the editor needs to offer valid choices.
struct EditContext {
    models: Vec<ModelInfo>,
    permissions: Vec<Permission>,
    default_permission: Option<String>,
    /// Whether the tool is on where the profile starts from.
    default_on: bool,
    lead_profiles: Vec<(String, String)>,
}

impl EditContext {
    fn levels(&self, model: &Value) -> Vec<ThinkingLevel> {
        self.models
            .iter()
            .find(|m| model["provider"] == *m.provider && model["modelId"] == *m.model_id)
            .map(|m| {
                m.supported_thinking_levels
                    .iter()
                    .filter_map(|l| ThinkingLevel::from_key(&l.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }
}

type Save = Rc<dyn Fn(Draft, &mut App) -> Task<Result<(), String>>>;

struct ChangeDialog {
    focus: FocusHandle,
    title: String,
    draft: Draft,
    context: EditContext,
    save: Save,
    saving: bool,
    error: Option<String>,
    /// Removed: nothing typed may bring it back when the dialog closes.
    removed: bool,
    picker: Option<Entity<Picker>>,
    instructions: Entity<TextArea>,
    percent: Entity<TextArea>,
    limit: Entity<TextArea>,
    /// The full settings being configured, and whether the tool is on.
    configure: Option<(Entity<ToolForm>, bool)>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for ChangeDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ProfilesPage {
    pub(super) fn open_editor(
        &mut self,
        item: &str,
        draft: Draft,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.row_of(item) else {
            return;
        };
        let lead = row.definition().is_some_and(|d| d["usableBy"] == "lead");
        let mut rule_sets: Vec<&Value> = self
            .rule_sets
            .iter()
            .filter(|r| r["enabled"] != false)
            .filter(|r| lead || r["id"] != "planning")
            .collect();
        rule_sets.sort_by_key(|r| {
            BUILTIN_RULE_SETS
                .iter()
                .position(|id| r["source"] == "builtin" && r["id"] == *id)
                .unwrap_or(BUILTIN_RULE_SETS.len())
        });
        let text = |value: &Value| value.as_str().unwrap_or("").to_string();
        let context = EditContext {
            models: usable_models(&self.models, self.providers.as_ref(), &[])
                .into_iter()
                .filter(|m| m.faux != Some(true))
                .cloned()
                .collect(),
            permissions: rule_sets
                .into_iter()
                .map(|r| Permission {
                    id: text(&r["id"]),
                    name: text(&r["name"]),
                    detail: text(&r["description"]),
                })
                .collect(),
            default_permission: self
                .effective(&row, |d| d.get("permissionRuleSetId").cloned(), cx)
                .map(|v| text(&v)),
            default_on: draft.key.strip_prefix("tool:").is_none_or(|tool| {
                self.seed_tool(&row, tool, cx)["enabled"]
                    .as_bool()
                    .unwrap_or(true)
            }),
            lead_profiles: self.lead_profiles(),
        };
        let (page, item) = (cx.weak_entity(), item.to_string());
        let save: Save = Rc::new(move |draft, cx| {
            page.update(cx, |this, cx| match this.row_of(&item) {
                Some(row) => this.persist_change(&row, draft, cx),
                None => Task::ready(Err("The profile is gone.".to_string())),
            })
            .unwrap_or_else(|_| Task::ready(Err("The profile is closed.".to_string())))
        });
        open(title, draft, context, save, window, cx);
    }
}

fn open(
    title: String,
    draft: Draft,
    context: EditContext,
    save: Save,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx: &mut Context<ChangeDialog>| {
        ChangeDialog::new(title, draft, context, save, window, cx)
    });
    let closing = view.clone();
    ModalLayer::open(
        view.clone(),
        ModalOptions {
            keep_on_outside_click: false,
            on_close: Some(Rc::new(move |_, cx| {
                closing.update(cx, |this, cx| this.flush(cx));
            })),
        },
        window,
        cx,
    );
    let focus = match &view.read(cx).picker {
        Some(picker) => picker.focus_handle(cx),
        None if view.read(cx).draft.key == "instructions" => {
            view.read(cx).instructions.focus_handle(cx)
        }
        None => view.read(cx).focus.clone(),
    };
    window.focus(&focus, cx);
}

/// A choice of the editor: a label, an explanation and a check on the chosen
/// one.
fn choice(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    selected: bool,
    default: bool,
    cx: &App,
) -> ButtonLike {
    let (label, detail): (SharedString, SharedString) = (label.into(), detail.into());
    let muted = cx.theme().colors.text.muted;
    ButtonLike::new(id.into(), label.clone())
        .size(ControlSize::Medium)
        .auto_height()
        .full_width()
        .selected(selected)
        .child(
            h_flex()
                .w_full()
                .gap_2()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .items_start()
                        .child(label)
                        .when(!detail.is_empty(), |el| {
                            el.child(Label::new(detail).color(TextColor::Muted))
                        }),
                )
                .when(default, |el| {
                    el.child(div().text_color(muted).child("Default"))
                })
                .child(div().w(rems(1.)).flex_none().when(selected, |el| {
                    el.child(
                        Icon::new(IconName::Check)
                            .size(IconSize::Small)
                            .color(TextColor::Accent),
                    )
                })),
        )
}

impl ChangeDialog {
    fn new(
        title: String,
        draft: Draft,
        context: EditContext,
        save: Save,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        let instructions = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("What should this profile do differently?")
                .accessible_name("Instructions")
                .tab_stop()
        });
        let number = |name: &'static str, placeholder: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| {
                TextArea::new(cx)
                    .single_line(true)
                    .placeholder(placeholder)
                    .accessible_name(name)
                    .tab_stop()
            })
        };
        let percent = number("Compact at percent", "", cx);
        let limit = number("Or compact at thousand tokens", "No token limit", cx);
        if draft.key == "instructions" {
            let text = draft.value.as_str().unwrap_or("").to_string();
            instructions.update(cx, |input, cx| input.set_text(text, cx));
        }
        for input in [&instructions, &percent, &limit] {
            let focus = input.focus_handle(cx);
            subscriptions.push(cx.on_blur(&focus, window, |this, _, cx| this.flush(cx)));
            subscriptions.push(cx.observe(input, |_, _, cx| cx.notify()));
        }
        for input in [&percent, &limit] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &TextAreaEvent, cx| {
                if matches!(event, TextAreaEvent::Submit) {
                    this.flush(cx)
                }
            }));
        }
        let picker = (draft.key == "model").then(|| {
            let weak = cx.weak_entity();
            let picker = cx.new(|cx| {
                Picker::new("profile-model-picker", PickerMode::Single, window, cx)
                    .dismiss_on_confirm(false)
                    .searchable("Search models", window, cx)
                    .width(rems(29.5))
                    .max_list_height(rems(20.))
                    .empty_text("Authenticate a provider before choosing a model.")
                    .footer(move |_, cx| {
                        weak.upgrade().map_or_else(
                            || div().into_any_element(),
                            |dialog| dialog.read(cx).reasoning(dialog.downgrade()),
                        )
                    })
            });
            subscriptions.push(cx.subscribe(&picker, |this, _, event: &PickerEvent, cx| {
                if let PickerEvent::Confirm(id) = event {
                    this.choose_model(id, cx);
                }
            }));
            picker
        });
        let mut this = Self {
            focus: cx.focus_handle(),
            title,
            draft,
            context,
            save,
            saving: false,
            error: None,
            removed: false,
            picker,
            instructions,
            percent,
            limit,
            configure: None,
            _subscriptions: subscriptions,
        };
        this.fill_numbers(cx);
        this.fill_picker(cx);
        this
    }

    fn compaction(&self) -> Value {
        if self.draft.value.is_object() {
            self.draft.value.clone()
        } else {
            json!({ "auto": true, "profile": "balanced", "customTriggerPercent": 80 })
        }
    }

    fn fill_numbers(&mut self, cx: &mut Context<Self>) {
        if self.draft.key != "compaction" {
            return;
        }
        let value = self.compaction();
        let percent = value["customTriggerPercent"]
            .as_u64()
            .unwrap_or(80)
            .to_string();
        let limit = general::token_limit_input(value["triggerTokenLimit"].as_u64());
        self.percent
            .update(cx, |input, cx| input.set_text(percent, cx));
        self.limit.update(cx, |input, cx| input.set_text(limit, cx));
    }

    fn fill_picker(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = &self.picker else {
            return;
        };
        let model = &self.draft.value["model"];
        let current = model["modelId"].as_str().map(|id| ModelRef {
            provider: model["provider"].as_str().unwrap_or("").to_string(),
            model_id: id.to_string(),
        });
        let models: Vec<&ModelInfo> = self.context.models.iter().collect();
        let sections = model_sections(&models, current.as_ref(), None);
        picker.update(cx, |picker, cx| picker.set_sections(sections, cx));
    }

    /// Saves a new value of the change; the dialog keeps what was saved.
    fn commit(&mut self, next: Draft, close: bool, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.saving = true;
        self.error = None;
        cx.notify();
        let task = (self.save)(next.clone(), cx);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(()) => {
                        this.draft = next;
                        if close {
                            this.configure = None;
                        }
                        this.fill_numbers(cx);
                        this.fill_picker(cx);
                    }
                    Err(e) => {
                        this.removed = false;
                        this.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set(&mut self, value: Value, cx: &mut Context<Self>) {
        let next = Draft {
            value,
            ..self.draft.clone()
        };
        self.commit(next, false, cx);
    }

    /// Saves what was typed and not saved yet.
    fn flush(&mut self, cx: &mut Context<Self>) {
        if self.removed {
            return;
        }
        match self.draft.key.as_str() {
            "instructions" => {
                let text = self.instructions.read(cx).text().to_string();
                if self.draft.value != *text {
                    self.set(text.into(), cx);
                }
            }
            "compaction" => {
                let mut value = self.compaction();
                if value["auto"] != true {
                    return;
                }
                let percent = self.percent.read(cx).text().trim().parse::<u64>().ok();
                if let Some(percent) = percent.filter(|p| (60..=90).contains(p))
                    && value["profile"] == "custom"
                {
                    value["customTriggerPercent"] = percent.into();
                }
                if let Some(limit) = general::parse_token_limit(self.limit.read(cx).text()) {
                    // No limit is left out unless the change already has one.
                    if limit.is_some() || !value["triggerTokenLimit"].is_null() {
                        value["triggerTokenLimit"] = limit.into();
                    }
                }
                if value != self.compaction() {
                    self.set(value, cx);
                }
            }
            _ => {}
        }
    }

    fn model_mode(&self) -> Mode {
        if self.draft.mode == Mode::Require {
            Mode::Require
        } else {
            Mode::Recommend
        }
    }

    /// A model choice unifies model and reasoning into one mode.
    fn set_model(&mut self, model: Value, thinking: Value, cx: &mut Context<Self>) {
        let draft = Draft {
            key: "model".into(),
            mode: self.draft.mode,
            value: json!({ "model": model, "thinking": thinking }),
        };
        self.commit(with_mode(&draft, self.model_mode()), false, cx);
    }

    fn choose_model(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(model) = model_of(id) else {
            return;
        };
        let model = json!({ "provider": model.provider, "modelId": model.model_id });
        let level = self.draft.value["thinking"]
            .as_str()
            .and_then(ThinkingLevel::from_key)
            .unwrap_or(ThinkingLevel::Off)
            .clamp_to(&self.context.levels(&model));
        self.set_model(model, level.key().into(), cx);
    }

    fn reasoning(&self, view: gpui::WeakEntity<Self>) -> AnyElement {
        let model = self.draft.value["model"].clone();
        let Some(current) = self
            .context
            .models
            .iter()
            .find(|m| model["provider"] == *m.provider && model["modelId"] == *m.model_id)
        else {
            return div().into_any_element();
        };
        let level = self.draft.value["thinking"]
            .as_str()
            .and_then(ThinkingLevel::from_key)
            .unwrap_or(ThinkingLevel::Off);
        reasoning_footer(
            &self.context.levels(&model),
            level,
            &model_name(current),
            None,
            move |level, _, cx| {
                let model = model.clone();
                let _ = view.update(cx, |this, cx| this.set_model(model, level.key().into(), cx));
            },
        )
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.removed = true;
        let task = (self.save)(with_mode(&self.draft, Mode::Settings), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(()) => ModalLayer::close(window, cx),
                Err(e) => {
                    this.removed = false;
                    this.error = Some(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_configure(&mut self, cx: &mut Context<Self>) {
        let Some(tool) = self
            .draft
            .key
            .strip_prefix("tool:")
            .and_then(|id| ROWS.iter().find(|t| t.id == id))
        else {
            return;
        };
        let profiles = self.context.lead_profiles.clone();
        let payload = self.draft.value.clone();
        let on = payload["enabled"] == true;
        let form = cx.new(|cx| {
            let mut form = ToolForm::new(tool, profiles, cx);
            form.load(payload, cx);
            form
        });
        cx.observe(&form, |_, _, cx| cx.notify()).detach();
        self.configure = Some((form, on));
        cx.notify();
    }

    fn on_off_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tool = self.draft.key.strip_prefix("tool:");
        let current = match tool {
            Some(_) => self.draft.value["enabled"].as_bool(),
            None => self.draft.value.as_bool(),
        };
        [(true, "On"), (false, "Off")]
            .into_iter()
            .map(|(on, label)| {
                let value = match tool {
                    Some(_) => {
                        let mut value = self.draft.value.clone();
                        value["enabled"] = on.into();
                        value
                    }
                    None => on.into(),
                };
                let default = tool.is_some() && self.context.default_on == on;
                choice(label, label, "", current == Some(on), default, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.set(value.clone(), cx)))
                    .into_any_element()
            })
            .collect()
    }

    fn body(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut choices: Vec<AnyElement> = Vec::new();
        let mut body: Vec<AnyElement> = Vec::new();
        match self.draft.key.as_str() {
            // The picker has its own padding around the search field and rows.
            "model" => body.extend(self.picker.clone().map(|picker| {
                div()
                    .mx(rems(-0.5))
                    .mt(rems(-0.5))
                    .child(picker)
                    .into_any_element()
            })),
            "permission" => {
                for option in &self.context.permissions {
                    let value = option.id.clone();
                    let row = choice(
                        SharedString::from(format!("permission-{}", option.id)),
                        option.name.clone(),
                        option.detail.clone(),
                        self.draft.value == *option.id,
                        self.context.default_permission.as_deref() == Some(&option.id),
                        cx,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.set(value.clone().into(), cx)),
                    );
                    choices.push(row.into_any_element());
                }
            }
            "compaction" => {
                let value = self.compaction();
                let auto = value["auto"] == true;
                let mut off = value.clone();
                off["auto"] = false.into();
                choices.push(
                    choice(
                        "compaction-off",
                        "Off",
                        "Do not compact automatically",
                        !auto,
                        false,
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.set(off.clone(), cx)))
                    .into_any_element(),
                );
                for (id, label, detail) in COMPACTION {
                    let mut next = value.clone();
                    next["auto"] = true.into();
                    next["profile"] = id.into();
                    let selected = auto && value["profile"] == id;
                    choices.push(
                        choice(id, label, detail, selected, false, cx)
                            .on_click(cx.listener(move |this, _, _, cx| this.set(next.clone(), cx)))
                            .into_any_element(),
                    );
                }
                let muted = cx.theme().colors.text.muted;
                let number = |label: &'static str, input: &Entity<TextArea>, unit: &'static str| {
                    TextInput::new(input)
                        .label(label)
                        .suffix(div().pr_1().text_color(muted).child(unit))
                        .into_any_element()
                };
                if auto && value["profile"] == "custom" {
                    body.push(number("Compact at", &self.percent, "%"));
                }
                if auto {
                    body.push(number("Or compact at", &self.limit, "k tokens"));
                }
            }
            "instructions" => {
                body.push(
                    TextInput::new(&self.instructions)
                        .min_lines(8.)
                        .max_lines(16.)
                        .hint("Added to the system prompt.")
                        .into_any_element(),
                );
            }
            key => {
                let tool = key
                    .strip_prefix("tool:")
                    .and_then(|id| ROWS.iter().find(|t| t.id == id));
                if tool.is_none_or(|t| !t.always) {
                    choices.extend(self.on_off_rows(cx));
                }
                let enabled = self.draft.value["enabled"] == true;
                if tool.is_some_and(|t| t.id == "plan_present") && enabled {
                    body.push(self.approval(cx));
                }
                if tool.is_some_and(|t| t.configurable) {
                    body.push(
                        h_flex()
                            .child(
                                Button::new("change-configure", "Configure")
                                    .icon(IconName::Settings)
                                    .style(ButtonStyle::Outlined)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        // The button goes away with the
                                        // content: keep focus (and Escape)
                                        // inside the dialog.
                                        window.focus(&this.focus, cx);
                                        this.start_configure(cx)
                                    })),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
        if !choices.is_empty() {
            // The rows' tint bleeds outward, so their text starts at the title.
            let choices = v_flex().mx(rems(-0.5)).gap_0p5().children(choices);
            body.insert(0, choices.into_any_element());
        }
        body
    }

    fn approval(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let current = self.draft.value["settings"]["approvalProfile"]
            .as_str()
            .map(str::to_string);
        let options = self
            .context
            .lead_profiles
            .iter()
            .map(|(name, label)| SegmentOption::new(name.clone(), label.clone()));
        let control = SegmentedControl::new("change-approval", "After approval")
            .chips()
            .size(ControlSize::Medium)
            .options(options)
            .selected(current)
            .on_select(move |name: &SharedString, _, cx| {
                let name = name.to_string();
                let _ = this.update(cx, |this, cx| {
                    let mut value = this.draft.value.clone();
                    value["settings"]["approvalProfile"] = name.into();
                    this.set(value, cx);
                });
            });
        FormField::new("After approval")
            .control(control)
            .hint("The profile to switch to.")
            .into_any_element()
    }

    /// The tool's full settings, saved together.
    fn configure_dialog(
        &self,
        form: Entity<ToolForm>,
        on: bool,
        cx: &mut Context<Self>,
    ) -> DialogShell {
        let tool = form.read(cx).tool;
        let toggle = (!tool.always).then(|| {
            let this = cx.weak_entity();
            let switch = Switch::new("change-tool-enabled", "Enable tool", on)
                .hide_label()
                .on_toggle(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(configure) = &mut this.configure {
                            configure.1 = on;
                            cx.notify();
                        }
                    });
                });
            // The switch's own padding is taken back.
            FormField::new("Enabled").control(h_flex().ml(rems(-0.5)).child(switch))
        });
        let valid = form.read(cx).valid(cx);
        let error = self.error_line(cx);
        let this = cx.weak_entity();
        DialogShell::new(
            "profile-configure-dialog",
            &self.focus,
            format!("Configure {}", tool.label),
        )
        .size(DialogSize::Small)
        .children(toggle)
        .when(on || tool.always, |el| el.child(form))
        .children(error)
        .footer(
            Button::new("change-configure-cancel", "Cancel")
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    this.configure = None;
                    cx.notify();
                })),
        )
        .footer(
            Button::new("change-configure-save", "Save")
                .style(ButtonStyle::Solid)
                .disabled(!valid || self.saving)
                .on_click(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        window.focus(&this.focus, cx);
                        let Some((form, on)) = &this.configure else {
                            return;
                        };
                        let mut value = form.read(cx).payload(cx);
                        if !tool.always {
                            value["enabled"] = (*on).into();
                        }
                        let next = Draft {
                            value,
                            ..this.draft.clone()
                        };
                        this.commit(next, true, cx);
                    });
                }),
        )
    }

    fn error_line(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let danger = cx.theme().status(Tone::Destructive).fg;
        self.error
            .clone()
            .map(|error| div().text_color(danger).child(error))
    }
}

impl Render for ChangeDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((form, on)) = &self.configure {
            return self.configure_dialog(form.clone(), *on, cx);
        }
        let error = self.error_line(cx);
        let body = self.body(cx);
        let size = if self.draft.key == "instructions" {
            DialogSize::Medium
        } else {
            DialogSize::Small
        };
        DialogShell::new("profile-change-dialog", &self.focus, self.title.clone())
            .size(size)
            .children(error)
            .children(body)
            .footer(
                div().mr_auto().child(
                    Button::new("change-remove", "Remove")
                        .style(ButtonStyle::Outlined)
                        .disabled(self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx))),
                ),
            )
            .footer(
                Button::new("change-done", "Done")
                    .style(ButtonStyle::Solid)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
    }
}
