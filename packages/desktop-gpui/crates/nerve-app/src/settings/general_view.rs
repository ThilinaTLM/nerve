//! The General page (the web's `GeneralSettingsPage.svelte` and
//! `ProjectCapabilityTrustNotice.svelte`): its controls and rows. What a
//! row shows and writes is in `general.rs`.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Focusable as _, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Window, div, rems,
};
use nerve_client::contracts::TrustState;
use nerve_ui::components::{RowGroup, RowText, SettingsSection};
use nerve_ui::prelude::*;

use super::general::{
    self, CLEARING_MODES, COMPACTION_PROFILES, Choices, Edit, Field, Page, Values, WARMING_MODES,
};
use super::layered::Layer;
use super::state::{AgentDocument, GeneralState};
use super::ui::{ChangeIndicator, LayerRow, ProjectOverrideMark, SplitColumns};
use super::view::SettingsView;
use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::trust::TrustDecisionActions;
use crate::views::model_picker::{model_name, model_of, model_sections, reasoning_footer};

const LAYERS: [Layer; 2] = [Layer::User, Layer::Project];

fn index(layer: Layer) -> usize {
    match layer {
        Layer::User => 0,
        Layer::Project => 1,
    }
}

/// The page's controls that keep state: the model pickers and text fields of
/// each layer.
pub(super) struct GeneralControls {
    pickers: [Entity<Picker>; 2],
    open: Option<Layer>,
    percent: [Entity<TextArea>; 2],
    limit: [Entity<TextArea>; 2],
    _subscriptions: Vec<Subscription>,
}

impl GeneralControls {
    pub(super) fn new(
        state: &Entity<GeneralState>,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        let pickers = LAYERS.map(|layer| {
            let weak = cx.weak_entity();
            let picker = cx.new(|cx| {
                Picker::new("settings-model-picker", PickerMode::Single, window, cx)
                    .dismiss_on_confirm(false)
                    .title("Model")
                    .show_count(true)
                    .searchable("Search models", window, cx)
                    .width(rems(20.))
                    .max_list_height(rems(20.))
                    .empty_text("Authenticate a provider before choosing a model.")
                    .footer(move |_, cx| {
                        weak.upgrade().map_or_else(
                            || div().into_any_element(),
                            |view| view.read(cx).model_footer(layer, view.downgrade(), cx),
                        )
                    })
            });
            subscriptions.push(cx.subscribe_in(
                &picker,
                window,
                move |this, _, event: &PickerEvent, _, cx| this.on_picker(layer, event, cx),
            ));
            picker
        });
        let mut inputs = |placeholder: &'static str, field: Field| {
            LAYERS.map(|layer| {
                let input =
                    cx.new(|cx| TextArea::new(cx).single_line(true).placeholder(placeholder));
                subscriptions.push(cx.subscribe_in(
                    &input,
                    window,
                    move |this, input, event: &TextAreaEvent, window, cx| {
                        let typing = input.focus_handle(cx).is_focused(window);
                        // The percent applies as it is typed, the token
                        // limit when entered or left.
                        match event {
                            TextAreaEvent::Changed if typing && field == Field::Percent => {
                                this.commit_input(layer, field, cx)
                            }
                            TextAreaEvent::Submit => this.commit_input(layer, field, cx),
                            _ => {}
                        }
                    },
                ));
                let focus = input.focus_handle(cx);
                subscriptions.push(cx.on_blur(&focus, window, move |this, window, cx| {
                    this.commit_input(layer, field, cx);
                    this.sync_general(window, cx);
                    cx.notify();
                }));
                input
            })
        };
        let percent = inputs("Compact at percent", Field::Percent);
        let limit = inputs("No limit", Field::TokenLimit);
        let _ = state;
        Self {
            pickers,
            open: None,
            percent,
            limit,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn close_picker(&mut self) {
        self.open = None;
    }
}

/// What the rows of one draw share.
struct Rows {
    page: Page,
    project: Option<String>,
    /// The project column is shown.
    columns: bool,
    stack_rows: bool,
    stack_halves: bool,
}

impl SettingsView {
    pub(super) fn general_ready(&self, cx: &App) -> bool {
        self.page != "general" || self.state.read(cx).page().is_some()
    }

    /// Writes one layer's new value.
    fn apply(&mut self, layer: Layer, edit: Edit, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            if let Some((page, _)) = state.page() {
                state.save(page.set(layer, &edit), cx);
            }
        });
    }

    fn reset(&mut self, layer: Layer, field: Field, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            if let Some((page, _)) = state.page() {
                state.save(page.reset(layer, field), cx);
            }
        });
    }

    fn commit_input(&mut self, layer: Layer, field: Field, cx: &mut Context<Self>) {
        let inputs = if field == Field::Percent {
            &self.general.percent
        } else {
            &self.general.limit
        };
        let text = inputs[index(layer)].read(cx).text().to_string();
        let value = if field == Field::Percent {
            general::parse_percent(&text).map(serde_json::Value::from)
        } else {
            general::parse_token_limit(&text).map(serde_json::Value::from)
        };
        if let Some(value) = value {
            self.apply(layer, Edit::Setting(field, value), cx);
        }
    }

    /// Brings the stateful controls up to the values on screen.
    pub(super) fn sync_general(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((page, _)) = self.state.read(cx).page() else {
            return;
        };
        for layer in LAYERS {
            let values = page.values(layer);
            let disabled = layer == Layer::Project && page.locked();
            for (input, text) in [
                (&self.general.percent, values.percent().to_string()),
                (
                    &self.general.limit,
                    general::token_limit_input(values.token_limit()),
                ),
            ] {
                let input = input[index(layer)].clone();
                let focused = input.focus_handle(cx).is_focused(window);
                input.update(cx, |input, cx| {
                    input.set_disabled(disabled, cx);
                    if !focused && input.text() != text {
                        input.load_document(text, cx);
                    }
                });
            }
        }
        if let Some(layer) = self.general.open {
            self.fill_picker(layer, cx);
        }
    }

    // ---------- the model picker ----------

    fn fill_picker(&mut self, layer: Layer, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let current = state
            .page()
            .and_then(|(page, _)| page.values(layer).model());
        let sections = model_sections(&state.models(), current.as_ref(), None);
        self.general.pickers[index(layer)].update(cx, |p, cx| p.set_sections(sections, cx));
    }

    fn toggle_picker(&mut self, layer: Layer, window: &mut Window, cx: &mut Context<Self>) {
        if self.general.open.take() != Some(layer) {
            self.general.open = Some(layer);
            self.fill_picker(layer, cx);
            let picker = self.general.pickers[index(layer)].clone();
            picker.update(cx, |p, cx| {
                p.reset(cx);
                p.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn on_picker(&mut self, layer: Layer, event: &PickerEvent, cx: &mut Context<Self>) {
        match event {
            PickerEvent::Dismiss => {
                self.general.open = None;
                cx.notify();
            }
            PickerEvent::Confirm(id) => {
                let Some(model) = model_of(id) else {
                    return;
                };
                let state = self.state.read(cx);
                let Some((page, _)) = state.page() else {
                    return;
                };
                let supported = state.supported_levels(&model);
                let level = page.values(layer).reasoning().clamp_to(&supported);
                let model = Some(model);
                self.apply(layer, Edit::Model { model, level }, cx);
            }
            _ => {}
        }
    }

    fn model_footer(&self, layer: Layer, view: gpui::WeakEntity<Self>, cx: &App) -> AnyElement {
        let state = self.state.read(cx);
        let Some((page, _)) = state.page() else {
            return div().into_any_element();
        };
        let values = page.values(layer);
        let Some(model) = values.model() else {
            return div().into_any_element();
        };
        reasoning_footer(
            &state.supported_levels(&model),
            values.reasoning(),
            &self.model_text(Some(&model), cx),
            None,
            move |level, _, cx| {
                let model = model.clone();
                let _ = view.update(cx, |this, cx| {
                    let model = Some(model);
                    this.apply(layer, Edit::Model { model, level }, cx)
                });
            },
        )
    }

    // ---------- value texts ----------

    fn model_text(&self, model: Option<&ModelRef>, cx: &App) -> String {
        match model {
            Some(model) => self
                .state
                .read(cx)
                .model_info(model)
                .map(model_name)
                .unwrap_or_else(|| model.model_id.clone()),
            None => "No model chosen".to_string(),
        }
    }

    fn rule_set_text(&self, id: &str, cx: &App) -> String {
        let state = self.state.read(cx);
        state
            .rule_sets
            .iter()
            .find(|r| r.id == id)
            .map_or_else(|| id.to_string(), |r| r.name.clone())
    }

    fn profile_text(&self, name: &str, cx: &App) -> String {
        let state = self.state.read(cx);
        state
            .profiles
            .iter()
            .find(|(n, _)| n == name)
            .map_or_else(|| name.to_string(), |(_, label)| label.clone())
    }

    /// A field's value as a reset names it.
    fn value_text(&self, values: &Values, field: Field, cx: &App) -> String {
        let choice = |choices: Choices| {
            let value = values.choice(field);
            choices
                .iter()
                .find(|c| c.0 == value)
                .map_or(value, |c| c.1)
                .to_string()
        };
        match field {
            Field::StartProfile => self.profile_text(&values.start_profile, cx),
            Field::Model => self.model_text(values.model().as_ref(), cx),
            Field::Permission => self.rule_set_text(values.permission(), cx),
            Field::Auto | Field::Warm | Field::Clear => {
                if values.flag(field) { "On" } else { "Off" }.to_string()
            }
            Field::Percent => format!("{}%", values.percent()),
            Field::TokenLimit => general::token_limit_text(values.token_limit()),
            Field::Strategy => choice(COMPACTION_PROFILES),
            Field::ClearMode => choice(CLEARING_MODES),
            Field::WarmMode => choice(WARMING_MODES),
        }
    }

    // ---------- controls ----------

    fn control_id(&self, what: &str, layer: Layer) -> SharedString {
        format!("{}-{what}-{}", self.tab_id, index(layer)).into()
    }

    fn disabled(&self, rows: &Rows, layer: Layer, preference: bool, cx: &App) -> bool {
        (layer == Layer::Project && rows.page.locked())
            || self.state.read(cx).saving(layer, preference)
    }

    fn switch(
        &self,
        rows: &Rows,
        field: Field,
        label: &str,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = match layer {
            Layer::User => label.to_string(),
            Layer::Project => format!("{label} in this project"),
        };
        let weak = cx.weak_entity();
        Switch::new(
            self.control_id(label, layer),
            name,
            rows.page.values(layer).flag(field),
        )
        .hide_label()
        .disabled(self.disabled(rows, layer, false, cx))
        .on_toggle(move |on, _, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.apply(layer, Edit::Setting(field, on.into()), cx)
            });
        })
        .into_any_element()
    }

    #[expect(clippy::too_many_arguments)]
    fn select(
        &self,
        what: &str,
        name: &str,
        layer: Layer,
        options: Vec<(String, String, Option<&'static str>)>,
        selected: &str,
        disabled: bool,
        edit: fn(Field, &str) -> Edit,
        field: Field,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = match layer {
            Layer::User => name.to_string(),
            Layer::Project => format!("{name} in this project"),
        };
        let weak = cx.weak_entity();
        let mut select = Select::new(
            self.control_id(what, layer),
            name,
            options
                .iter()
                .map(|(value, label, _)| (value.clone().into(), label.clone().into()))
                .collect(),
            selected.to_string(),
        )
        .placeholder(match field {
            Field::StartProfile => self.profile_text(selected, cx),
            _ => self.rule_set_text(selected, cx),
        })
        .full_width()
        .disabled(disabled)
        .on_change(move |value, _, cx| {
            let edit = edit(field, value);
            let _ = weak.update(cx, |this, cx| this.apply(layer, edit, cx));
        });
        for (value, _, detail) in options {
            if let Some(detail) = detail {
                select = select.detail(value, detail);
            }
        }
        div().w_full().child(select).into_any_element()
    }

    fn choice_select(
        &self,
        rows: &Rows,
        field: Field,
        label: &str,
        choices: Choices,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let options = choices
            .iter()
            .map(|c| (c.0.to_string(), c.1.to_string(), Some(c.2)))
            .collect();
        self.select(
            label,
            label,
            layer,
            options,
            rows.page.values(layer).choice(field),
            self.disabled(rows, layer, false, cx),
            |field, value| Edit::Setting(field, value.into()),
            field,
            cx,
        )
    }

    fn model_control(&self, rows: &Rows, layer: Layer, cx: &mut Context<Self>) -> AnyElement {
        let values = rows.page.values(layer);
        let model = values.model();
        let state = self.state.read(cx);
        let info = model.as_ref().and_then(|m| state.model_info(m));
        let text = match (&model, info) {
            (Some(model), Some(_)) => {
                let name = self.model_text(Some(model), cx);
                let level = values.reasoning();
                if level != ThinkingLevel::Off && state.supported_levels(model).contains(&level) {
                    format!("{name} · {}", level.label())
                } else {
                    name
                }
            }
            (Some(model), None) => format!("{} · Unavailable", model.model_id),
            (None, _) => "Choose model".to_string(),
        };
        let name = match layer {
            Layer::User => "Default model",
            Layer::Project => "Default model in this project",
        };
        let open = self.general.open == Some(layer);
        let weak = cx.weak_entity();
        let trigger = ButtonLike::new(self.control_id("model", layer), format!("{name}: {text}"))
            .style(ButtonStyle::Outlined)
            .full_width()
            .selected(open)
            .disabled(self.disabled(rows, layer, false, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.toggle_picker(layer, window, cx)
            }))
            .child(div().flex_1().min_w_0().truncate().child(text))
            .child(Icon::new(IconName::ChevronDown).size(IconSize::Small));
        let popover = Popover::new(
            self.control_id("model-popover", layer),
            div().w_full().child(trigger),
        )
        .placement(PopoverPlacement::BelowStart)
        .when(open, |p| {
            p.content(self.general.pickers[index(layer)].clone())
        })
        .on_dismiss(move |_, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.general.open = None;
                cx.notify();
            });
        });
        div().w_full().child(popover).into_any_element()
    }

    fn number_control(
        &self,
        rows: &Rows,
        input: &[Entity<TextArea>; 2],
        unit: &'static str,
        layer: Layer,
        cx: &App,
    ) -> AnyElement {
        h_flex()
            .gap_2()
            .child(
                div()
                    .w(rems(6.))
                    .child(TextInput::new(&input[index(layer)])),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(cx.theme().colors.text.muted)
                    .child(unit),
            )
            .when(rows.page.locked() && layer == Layer::Project, |el| {
                el.opacity(0.6)
            })
            .into_any_element()
    }

    // ---------- rows ----------

    fn row(
        &self,
        rows: &Rows,
        field: Field,
        text: RowText,
        control: &dyn Fn(&Self, Layer, &mut Context<Self>) -> AnyElement,
        cx: &mut Context<Self>,
    ) -> LayerRow {
        let mut text = text;
        // The project's name marks a row it overrides while its column is
        // hidden (also while its file is untrusted).
        if let Some(project) = &rows.project
            && !rows.columns
            && rows.page.is_set(Layer::Project, field)
        {
            text = text.mark(ProjectOverrideMark::new(
                format!("overridden-{field:?}"),
                project.clone(),
            ));
        }
        let reset = |layer: Layer, label: String, cx: &mut Context<Self>| {
            let weak = cx.weak_entity();
            let disabled = self.state.read(cx).saving(layer, field.is_preference());
            ChangeIndicator::new(
                self.control_id(&format!("reset-{field:?}"), layer),
                label,
                move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.reset(layer, field, cx));
                },
            )
            .disabled(disabled)
        };
        let user_reset = rows.page.is_set(Layer::User, field).then(|| {
            let value = self.value_text(&rows.page.defaults, field, cx);
            reset(Layer::User, format!("Reset to default ({value})"), cx)
        });
        let project_reset = (rows.columns
            && !rows.page.locked()
            && rows.page.is_set(Layer::Project, field))
        .then(|| {
            let value = self.value_text(&rows.page.user, field, cx);
            reset(Layer::Project, format!("Use the User value ({value})"), cx)
        });
        let user = control(self, Layer::User, cx);
        let mut row = LayerRow::new(text, user)
            .user_reset(user_reset)
            .stacked(if rows.columns {
                rows.stack_halves
            } else {
                rows.stack_rows
            });
        if rows.columns {
            row = row
                .project(control(self, Layer::Project, cx))
                .project_reset(project_reset);
        }
        row
    }

    fn toggle_row(
        &self,
        rows: &Rows,
        field: Field,
        label: &'static str,
        description: &'static str,
        cx: &mut Context<Self>,
    ) -> LayerRow {
        let text = RowText::new(label).description(description);
        let control =
            |this: &Self, layer, cx: &mut Context<Self>| this.switch(rows, field, label, layer, cx);
        self.row(rows, field, text, &control, cx).switches()
    }

    fn choice_row(
        &self,
        rows: &Rows,
        field: Field,
        label: &'static str,
        choices: Choices,
        cx: &mut Context<Self>,
    ) -> LayerRow {
        let control = |this: &Self, layer, cx: &mut Context<Self>| {
            this.choice_select(rows, field, label, choices, layer, cx)
        };
        self.row(rows, field, RowText::new(label), &control, cx)
    }

    /// A link to another page after a row's description.
    fn page_link(
        &self,
        label: &'static str,
        page: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        Button::new(label, format!("{label} →"))
            .size(ControlSize::Compact)
            .on_click(cx.listener(move |this, _, _, cx| this.show_page(page, cx)))
    }

    fn section(&self, rows: &Rows, id: &'static str, title: &'static str) -> SettingsSection {
        let mut section = SettingsSection::new(id, title).divided();
        if let Some(project) = &rows.project
            && rows.columns
            && !rows.stack_halves
        {
            section = section.above(SplitColumns::new(project.clone(), rows.page.locked()));
        }
        section
    }

    fn sections(&self, rows: &Rows, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let page = &rows.page;
        let anywhere = |test: &dyn Fn(&Values) -> bool| page.anywhere(rows.columns, test);

        let profile = |this: &Self, layer, cx: &mut Context<Self>| {
            let state = this.state.read(cx);
            let options = state
                .profiles
                .iter()
                .map(|(name, label)| (name.clone(), label.clone(), None))
                .collect();
            let disabled = this.disabled(rows, layer, true, cx) || !state.has_preferences(layer);
            this.select(
                "profile",
                "Start profile",
                layer,
                options,
                &rows.page.values(layer).start_profile,
                disabled,
                |_, value| Edit::StartProfile(value.to_string()),
                Field::StartProfile,
                cx,
            )
        };
        let new_conversations = self
            .section(rows, "new-conversations", "New conversations")
            .row(self.row(
                rows,
                Field::StartProfile,
                RowText::new("Start new conversations with").description(
                    "The profile applied when a conversation starts. Plan approval switches to \
                     the profile set in Tools → Plan review.",
                ),
                &profile,
                cx,
            ));

        let model =
            |this: &Self, layer, cx: &mut Context<Self>| this.model_control(rows, layer, cx);
        let permission = |this: &Self, layer, cx: &mut Context<Self>| {
            let options = this
                .state
                .read(cx)
                .rule_sets
                .iter()
                .map(|r| (r.id.clone(), r.name.clone(), None))
                .collect();
            this.select(
                "permission",
                "Default permission rule set",
                layer,
                options,
                rows.page.values(layer).permission(),
                this.disabled(rows, layer, false, cx),
                |_, value| Edit::Setting(Field::Permission, value.into()),
                Field::Permission,
                cx,
            )
        };
        let model_section = self
            .section(rows, "model", "Model and permissions")
            .row(
                self.row(
                    rows,
                    Field::Model,
                    RowText::new("Model")
                        .description("The model decides which reasoning levels exist.")
                        .hint(self.page_link("Scoped models", "models", cx)),
                    &model,
                    cx,
                ),
            )
            .row(
                self.row(
                    rows,
                    Field::Permission,
                    RowText::new("Permissions")
                        .description("Baseline guardrails always apply underneath.")
                        .hint(self.page_link("Manage rules", "permission-rules", cx)),
                    &permission,
                    cx,
                ),
            );

        let mut auto = RowGroup::new().row(self.toggle_row(
            rows,
            Field::Auto,
            "Auto-compact",
            "Summarizes older messages near the context limit and keeps about 10,000 tokens of \
             recent ones.",
            cx,
        ));
        if anywhere(&|v| v.flag(Field::Auto)) {
            auto = auto.row(self.choice_row(
                rows,
                Field::Strategy,
                "Compaction strategy",
                COMPACTION_PROFILES,
                cx,
            ));
            if anywhere(&|v| v.choice(Field::Strategy) == "custom") {
                let percent = |this: &Self, layer, cx: &mut Context<Self>| {
                    if rows.page.values(layer).choice(Field::Strategy) == "custom" {
                        this.number_control(rows, &this.general.percent, "%", layer, cx)
                    } else {
                        div()
                            .text_role(TextRole::Caption)
                            .text_color(cx.theme().colors.text.muted)
                            .child("Only with Custom")
                            .into_any_element()
                    }
                };
                auto = auto.row(self.row(
                    rows,
                    Field::Percent,
                    RowText::new("Compact at").description("60–90% of the context used."),
                    &percent,
                    cx,
                ));
            }
            let limit = |this: &Self, layer, cx: &mut Context<Self>| {
                this.number_control(rows, &this.general.limit, "k tokens", layer, cx)
            };
            auto = auto.row(self.row(
                rows,
                Field::TokenLimit,
                RowText::new("Or at token count").description(
                    "Compacts at this many tokens even below the percent, whichever comes \
                         first. Leave empty for no limit.",
                ),
                &limit,
                cx,
            ));
        }
        let mut clearing = RowGroup::new().row(self.toggle_row(
            rows,
            Field::Clear,
            "Clear old tool output",
            "Replaces older large output with a note pointing to its saved file.",
            cx,
        ));
        if anywhere(&|v| v.flag(Field::Clear)) {
            clearing = clearing.row(self.choice_row(
                rows,
                Field::ClearMode,
                "Clearing strategy",
                CLEARING_MODES,
                cx,
            ));
        }
        let compaction = self
            .section(rows, "compaction", "Compaction")
            .description(
                "Keeps long conversations within the context limit: summarizes between agent \
                 iterations and can clear old tool output.",
            )
            .row(auto)
            .row(clearing);

        let mut warm = RowGroup::new().row(self.toggle_row(
            rows,
            Field::Warm,
            "Keep the cache warm",
            "Refreshes just before the provider's cache would expire.",
            cx,
        ));
        if anywhere(&|v| v.flag(Field::Warm)) {
            warm = warm.row(self.choice_row(
                rows,
                Field::WarmMode,
                "When to refresh",
                WARMING_MODES,
                cx,
            ));
        }
        let cache = self
            .section(rows, "prompt-cache", "Prompt cache")
            .info(
                "During long pauses Nerve resends the conversation's last request, capped at one \
                 output token, so the provider keeps it cached. Each refresh costs a cache read, \
                 usually much less than writing the cache again, and is included in the \
                 conversation's cost. “While working and idle” also refreshes after a reply and \
                 while waiting for your approval or answer, for up to 30 minutes, only when the \
                 expected savings justify it.",
            )
            .row(warm);

        vec![
            ("new-conversations", new_conversations.into_any_element()),
            ("model", model_section.into_any_element()),
            ("compaction", compaction.into_any_element()),
            ("prompt-cache", cache.into_any_element()),
        ]
    }

    // ---------- notices ----------

    /// The `agent.json` notice of a layer: unavailable, waiting, declined or
    /// (the project's, with its column shown) trusted.
    fn file_notice(
        &self,
        layer: Layer,
        columns: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.state.read(cx);
        let id = self.control_id("agent-notice", layer);
        let (trust, digest) = match state.agent_document(layer)? {
            AgentDocument::Unavailable { codes } => {
                let title = format!(
                    "Configuration is unavailable: {}. Review and preview a repair, then reload. \
                     Dismissal never repairs or grants trust.",
                    codes.join(", ")
                );
                let entity = self.state.clone();
                return Some(
                    Callout::new(id, Tone::Warning, title)
                        .action(
                            Button::new(self.control_id("agent-reload", layer), "Reload")
                                .style(ButtonStyle::Outlined)
                                .size(ControlSize::Small)
                                .on_click(move |_, _, cx| {
                                    entity.update(cx, |s, cx| s.reload(layer, false, cx))
                                }),
                        )
                        .into_any_element(),
                );
            }
            AgentDocument::Available { trust, digest, .. } => {
                let trust = match layer {
                    Layer::User => state.user_trust(),
                    Layer::Project => *trust,
                };
                (trust?, digest)
            }
        };
        if digest == "missing" {
            return None;
        }
        if trust == TrustState::Trusted && !columns {
            return None;
        }
        // The web's wording (`ProjectCapabilityTrustNotice.svelte`).
        let (subject, lower, effect, sentence) = match layer {
            Layer::User => (
                "Your agent settings file",
                "your agent settings file",
                "the last version you trusted stays in effect",
                "The last version you trusted stays in effect",
            ),
            Layer::Project => (
                "This project's settings file",
                "this project's settings file",
                "the project uses your settings and its column is locked",
                "The project uses your settings and its column is locked",
            ),
        };
        let review = state.review(layer);
        let problem = review.notice.clone().or_else(|| review.error.clone());
        let changed = review.changed_since_decision;
        let busy = review.busy;
        let (tone, title, text) = match trust {
            TrustState::NeedsReview => (
                Tone::Warning,
                format!("{subject} is waiting for your review"),
                Some(problem.unwrap_or_else(|| {
                    let changed = if changed {
                        "Changed outside Nerve's settings. "
                    } else {
                        ""
                    };
                    format!("{changed}Until you trust it, {effect}.")
                })),
            ),
            TrustState::Declined => (
                Tone::Neutral,
                format!("You declined {lower}"),
                Some(problem.unwrap_or_else(|| {
                    let changed = if changed { "It changed since. " } else { "" };
                    format!("{changed}{sentence}.")
                })),
            ),
            TrustState::Trusted => (
                Tone::Neutral,
                problem.unwrap_or_else(|| {
                    format!("{subject} is trusted. Edits you make in Nerve keep it trusted.")
                }),
                None,
            ),
        };
        let (open, decline) = (self.state.clone(), self.state.clone());
        let revoke = self.state.clone();
        let actions = TrustDecisionActions::new(self.control_id("agent-trust", layer), trust)
            .busy(busy)
            .on_trust(move |_, cx| open.update(cx, |s, cx| s.open_review(layer, cx)))
            .on_decline(move |_, cx| decline.update(cx, |s, cx| s.decline(layer, cx)))
            .on_revoke(move |_, cx| revoke.update(cx, |s, cx| s.decline(layer, cx)));
        let mut callout = Callout::new(id, tone, title).icon(IconName::ShieldCheck);
        if let Some(text) = text {
            callout = callout.text(text);
        }
        Some(callout.action(actions).into_any_element())
    }

    /// The page's blocks under the header.
    pub(super) fn general_blocks(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let columns = self.columns(cx);
        let project = self.project_name().map(str::to_string);
        let mut blocks: Vec<(&'static str, AnyElement)> = Vec::new();
        for layer in [Layer::User, Layer::Project] {
            if layer == Layer::Project && project.is_none() {
                continue;
            }
            blocks.extend(self.file_notice(layer, columns, cx).map(|n| ("", n)));
        }
        let state = self.state.read(cx);
        let page = state.page();
        if let Some(error) = state.error().map(str::to_string) {
            let mut callout = Callout::new("settings-error", Tone::Destructive, error);
            for layer in LAYERS {
                if !state.preferences_unavailable(layer) {
                    continue;
                }
                let label = match (project.is_some(), layer) {
                    (false, _) => "Reload defaults",
                    (true, Layer::User) => "Reload defaults (User)",
                    (true, Layer::Project) => "Reload defaults (Project)",
                };
                let entity = self.state.clone();
                callout = callout.action(
                    Button::new(self.control_id("defaults-reload", layer), label)
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            entity.update(cx, |s, cx| s.reload(layer, true, cx))
                        }),
                );
            }
            blocks.push(("", callout.into_any_element()));
        }
        let Some((page, conflict)) = page else {
            let well = cx.theme().colors.element.hover;
            for _ in 0..2 {
                blocks.push((
                    "",
                    div()
                        .w_full()
                        .h_10()
                        .rounded(nerve_ui::style::radius::LG)
                        .bg(well)
                        .into_any_element(),
                ));
            }
            return blocks;
        };
        if conflict {
            blocks.push((
                "",
                Callout::new(
                    "settings-reasoning",
                    Tone::Destructive,
                    "Reasoning conflict: the selected model does not support this explicit \
                     reasoning level. Choose a compatible model and reasoning level together.",
                )
                .into_any_element(),
            ));
        }
        let rows = Rows {
            page,
            project,
            columns,
            stack_rows: self.stack_rows(window),
            stack_halves: self.stack_halves(window),
        };
        blocks.extend(self.sections(&rows, cx));
        blocks
    }
}
