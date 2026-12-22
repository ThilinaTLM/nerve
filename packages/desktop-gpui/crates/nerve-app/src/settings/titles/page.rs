//! The page (the web's `TitlesSettingsPage.svelte`). It reads the settings and
//! the model list; only Run test asks the daemon to call a model.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::ModelInfo;
use nerve_ui::components::{
    Callout, EmptyState, FieldRow, Picker, PickerEvent, PickerMode, Popover, PopoverPlacement,
    RowText, SettingsSection, Switch, ToggleRow,
};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::{SAMPLE_PROMPT, Status, compatible, status};
use crate::composer::settings::ModelRef;
use crate::composer::state::usable_models;
use crate::hub::HubEvent;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::page::{PageContext, PageEvent, PageLayout, SettingsPage};
use crate::settings::store::{SettingsStore, settings_store};
use crate::settings::ui::hanging_link;
use crate::views::model_picker::{model_name, model_of, model_sections};

pub struct TitlesPage {
    api: Rc<dyn SettingsApi>,
    store: Entity<SettingsStore>,
    models: Vec<ModelInfo>,
    /// The connected providers, once read.
    configured: Option<HashSet<String>>,
    error: Option<String>,
    picker: Entity<Picker>,
    choosing: bool,
    /// The `conversationTitles` last seen; a result belongs to one value.
    seen: Value,
    testing: bool,
    result: Option<Value>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for TitlesPage {}

impl TitlesPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (hub, api) = {
            let documents = ctx.documents.read(cx);
            (documents.hub().clone(), documents.api())
        };
        let store = settings_store(&hub, cx);
        let picker = cx.new(|cx| {
            Picker::new("title-model-picker", PickerMode::Single, window, cx)
                .title("Title model")
                .show_count(true)
                .searchable("Search models", window, cx)
                .width(rems(20.))
                .max_list_height(rems(20.))
                .empty_text("Authenticate a provider before choosing a model.")
        });
        let subscriptions = vec![
            cx.observe(&store, |this, _, cx| {
                this.follow(cx);
                cx.notify();
            }),
            cx.subscribe(&picker, |this: &mut Self, _, event, cx| match event {
                PickerEvent::Confirm(id) => {
                    this.choosing = false;
                    if let Some(model) = model_of(id) {
                        this.save(this.enabled(), Some(model), cx);
                    }
                    cx.notify();
                }
                PickerEvent::Dismiss => {
                    this.choosing = false;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe(
                &hub,
                |this: &mut Self, _, event: &HubEvent, cx| match event {
                    HubEvent::Connected | HubEvent::WorkbenchConnected => this.load_models(cx),
                    HubEvent::WorkbenchNotice { event_type, .. }
                        if matches!(
                            event_type.as_str(),
                            "providers.catalog_changed" | "auth.providers_changed"
                        ) =>
                    {
                        this.load_models(cx)
                    }
                    _ => {}
                },
            ),
        ];
        let mut this = Self {
            api,
            store,
            models: Vec::new(),
            configured: None,
            error: None,
            picker,
            choosing: false,
            seen: Value::Null,
            testing: false,
            result: None,
            _subscriptions: subscriptions,
        };
        this.follow(cx);
        this.load_models(cx);
        this
    }

    fn load_models(&mut self, cx: &mut Context<Self>) {
        let models = self.api.call(Method::ModelList, json!({}));
        let providers = self.api.call(Method::ProvidersList, json!({}));
        cx.spawn(async move |this, cx| {
            let (models, providers) = (models.await, providers.await);
            let _ = this.update(cx, |this, cx| {
                match (models, providers) {
                    (Ok(models), Ok(providers)) => {
                        this.models =
                            serde_json::from_value(models["models"].clone()).unwrap_or_default();
                        this.configured = Some(
                            providers["providers"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|p| p["configured"] == true)
                                .filter_map(|p| p["provider"].as_str().map(str::to_string))
                                .collect(),
                        );
                        this.error = None;
                    }
                    (Err(e), _) | (_, Err(e)) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn titles(&self, cx: &App) -> Option<Value> {
        Some(self.store.read(cx).draft()?["conversationTitles"].clone())
    }

    /// Drops a test result once the settings it was made with change.
    fn follow(&mut self, cx: &App) {
        let titles = self.titles(cx).unwrap_or(Value::Null);
        if titles != self.seen {
            self.seen = titles;
            self.result = None;
        }
    }

    fn enabled(&self) -> bool {
        self.seen["enabled"] == true
    }

    fn chosen(&self) -> Option<ModelRef> {
        let model = &self.seen["model"];
        Some(ModelRef {
            provider: model["provider"].as_str()?.to_string(),
            model_id: model["modelId"].as_str()?.to_string(),
        })
    }

    /// The models that can be chosen.
    fn usable(&self) -> Vec<&ModelInfo> {
        usable_models(&self.models, self.configured.as_ref(), &[])
            .into_iter()
            .filter(|m| compatible(m))
            .collect()
    }

    /// Saves both fields, so neither the switch nor the picker loses the other.
    fn save(&mut self, enabled: bool, model: Option<ModelRef>, cx: &mut Context<Self>) {
        let model = model.map(|m| json!({ "provider": m.provider, "modelId": m.model_id }));
        let patch = json!({ "conversationTitles": { "enabled": enabled, "model": model } });
        self.store
            .update(cx, |store, cx| store.update(patch, true, cx));
    }

    fn run_test(&mut self, cx: &mut Context<Self>) {
        self.testing = true;
        self.result = None;
        let tested = self.seen.clone();
        let reply = self.api.call(Method::TitlesTest, json!({}));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.testing = false;
                if this.seen == tested {
                    this.result =
                        Some(result.unwrap_or_else(|_| json!({ "category": "unavailable" })));
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choosing = !self.choosing;
        if self.choosing {
            let sections = model_sections(&self.usable(), self.chosen().as_ref(), None);
            self.picker.update(cx, |picker, cx| {
                picker.set_sections(sections, cx);
                picker.reset(cx);
                picker.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn model_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let text = match self.chosen() {
            None => "Choose model".to_string(),
            Some(chosen) => {
                let known = self
                    .usable()
                    .into_iter()
                    .find(|m| m.provider == chosen.provider && m.model_id == chosen.model_id);
                match known {
                    Some(model) => model_name(model),
                    None if self.configured.is_none() => chosen.model_id,
                    None => format!("{} · Unavailable", chosen.model_id),
                }
            }
        };
        let trigger = ButtonLike::new("title-model", format!("Title model: {text}"))
            .style(ButtonStyle::Outlined)
            .full_width()
            .selected(self.choosing)
            .disabled(!self.enabled() || self.configured.is_none())
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_picker(window, cx)),
            )
            .child(div().flex_1().min_w_0().truncate().child(text))
            .child(Icon::new(IconName::ChevronDown).size(IconSize::Small));
        let weak = cx.weak_entity();
        let popover = Popover::new("title-model-popover", div().w_full().child(trigger))
            .placement(PopoverPlacement::BelowStart)
            .when(self.choosing, |p| p.content(self.picker.clone()))
            .on_dismiss(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.choosing = false;
                    cx.notify();
                });
            });
        div().w_full().child(popover).into_any_element()
    }

    fn result_callout(&self) -> Option<AnyElement> {
        let result = self.result.as_ref()?;
        let category = result["category"].as_str().unwrap_or("unavailable");
        let (tone, text) = if category == "success" {
            let title = result["title"].as_str().unwrap_or_default();
            let ms = result["latencyMs"].as_f64().unwrap_or_default().round();
            (Tone::Success, format!("{title} · {ms} ms"))
        } else {
            (Tone::Destructive, category.to_string())
        };
        Some(Callout::new("title-test-result", tone, SharedString::from(text)).into_any_element())
    }
}

impl SettingsPage for TitlesPage {
    fn blocks(
        &mut self,
        _item: Option<&str>,
        layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        if self.titles(cx).is_none() {
            return vec![("", EmptyState::new("Loading…", "").into_any_element())];
        }
        // Until the providers are read, a chosen model is not judged.
        let status = match status(self.enabled(), self.chosen().as_ref(), &self.usable()) {
            Status::Unavailable if self.configured.is_none() => None,
            other => Some(other),
        };
        let switch_on = self.enabled();
        let page = cx.weak_entity();
        let notice = Callout::new(
            "title-privacy",
            Tone::Brand,
            "Sends a shortened version of each new conversation's first prompt to the selected provider, which may bill for usage. It can differ from your coding agent's provider.",
        );
        let toggle = ToggleRow::new(
            RowText::new("Improve titles with AI")
                .description("Off by default. Existing conversations are never retitled."),
            Switch::new("title-enabled", "Improve titles with AI", switch_on).on_toggle(
                move |next, _, cx| {
                    let _ = page.update(cx, |this, cx| this.save(next, this.chosen(), cx));
                },
            ),
        );
        let link = hanging_link(
            Button::new("title-providers", "Providers →")
                .size(ControlSize::Compact)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PageEvent::Show("providers")))),
        );
        let model = FieldRow::new(
            RowText::new("Model")
                .description(
                    "A small, fast text model works best, such as Flash-Lite, GPT-5 nano or Haiku.",
                )
                .hint(link),
        )
        .control(self.model_control(cx))
        .stacked(layout.narrow);
        let titles = SettingsSection::new("ai-titles", "AI titles")
            .info("New conversations always get an instant local title first. An AI title replaces it in the background, once, and never overrides a name you set.")
            .divided()
            .row(toggle)
            .row(model);
        let warning = match status {
            Some(Status::NoModel) => {
                Some("Choose a model to start. Until then, local titles are used.")
            }
            Some(Status::Unavailable) => Some(
                "This model isn't available with your connected providers. Local titles are used until you choose another model or reconnect its provider.",
            ),
            _ => None,
        };
        let run = h_flex()
            .gap_2()
            .justify_end()
            .when(self.testing, |el| {
                el.child(Spinner::new().size(IconSize::Small))
            })
            .child(
                Button::new("title-test", "Run test")
                    .style(ButtonStyle::Outlined)
                    .disabled(status != Some(Status::Ready) || self.testing)
                    .on_click(cx.listener(|this, _, _, cx| this.run_test(cx))),
            );
        let test = SettingsSection::new("title-test-section", "Test")
            .info("Uses a built-in sample prompt, never one of your conversations.")
            .row(
                FieldRow::new(RowText::new("Sample prompt").description(SAMPLE_PROMPT))
                    .control(run)
                    .stacked(layout.narrow),
            );
        let mut blocks = Vec::new();
        if let Some(error) = &self.error {
            let callout = Callout::new("title-error", Tone::Destructive, error.clone());
            blocks.push(("", callout.into_any_element()));
        }
        blocks.push(("", notice.into_any_element()));
        blocks.push(("ai-titles", titles.into_any_element()));
        if let Some(warning) = warning {
            let callout = Callout::new("title-warning", Tone::Warning, warning);
            blocks.push(("", callout.into_any_element()));
        }
        blocks.push(("test", test.into_any_element()));
        blocks.extend(self.result_callout().map(|callout| ("", callout)));
        blocks
    }

    fn ready(&self, cx: &App) -> bool {
        self.titles(cx).is_some()
    }
}
