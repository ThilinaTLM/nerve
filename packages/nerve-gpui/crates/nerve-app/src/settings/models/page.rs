//! Settings › Scoped models: the user's hand-picked list of the models the
//! composer offers (the web's `ModelsSettingsPage`, `ScopedModelsAddAction`
//! and `ScopedModelsController`).

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter,
    InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::ModelInfo;
use nerve_ui::components::{
    Callout, EmptyState, GroupLabel, PageItem, PageList, Picker, PickerEvent, PickerMode, Popover,
    PopoverPlacement, Tooltip,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::scoped::scoped_groups;
use crate::composer::settings::ModelRef;
use crate::composer::state::usable_models;
use crate::hub::HubEvent;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::views::model_picker::{compact_tokens, model_name, model_of, model_sections};

type Blocks = Vec<(&'static str, AnyElement)>;

/// The user's conversation defaults, as far as this page needs them.
#[derive(Clone, Debug, PartialEq)]
struct Stored {
    revision: Value,
    digest: Value,
    scoped: Vec<ModelRef>,
}

fn models_of(value: &Value) -> Vec<ModelRef> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            Some(ModelRef {
                provider: m["provider"].as_str()?.to_string(),
                model_id: m["modelId"].as_str()?.to_string(),
            })
        })
        .collect()
}

fn parse_stored(value: &Value) -> Option<Stored> {
    (value["status"] == "available").then(|| Stored {
        revision: value["source"]["revision"].clone(),
        digest: value["source"]["digest"].clone(),
        scoped: models_of(&value["effective"]["scopedModels"]),
    })
}

pub struct ModelsPage {
    api: Rc<dyn SettingsApi>,
    stored: Option<Stored>,
    /// The list being saved; changes show at once and save in order.
    pending: Option<Vec<ModelRef>>,
    saving: bool,
    error: Option<String>,
    models: Vec<ModelInfo>,
    configured: Option<HashSet<String>>,
    picker: Entity<Picker>,
    adding: bool,
    generation: u64,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for ModelsPage {}

impl ModelsPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (hub, api) = {
            let documents = ctx.documents.read(cx);
            (documents.hub().clone(), documents.api())
        };
        let picker = cx.new(|cx| {
            Picker::new("scoped-model-picker", PickerMode::Single, window, cx)
                .title("Add model")
                .show_count(true)
                .searchable("Search models", window, cx)
                .width(rems(20.))
                .max_list_height(rems(20.))
                .empty_text("No models match.")
        });
        let subscriptions = vec![
            cx.subscribe(&picker, |this: &mut Self, _, event, cx| match event {
                PickerEvent::Confirm(id) => {
                    this.adding = false;
                    if let Some(model) = model_of(id) {
                        this.add(model, cx);
                    }
                    cx.notify();
                }
                PickerEvent::Dismiss => {
                    this.adding = false;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe(
                &hub,
                |this: &mut Self, _, event: &HubEvent, cx| match event {
                    HubEvent::Connected | HubEvent::WorkbenchConnected => {
                        this.load(cx);
                        this.load_models(cx);
                    }
                    HubEvent::ConversationDefaultsChanged => this.load(cx),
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
            stored: None,
            pending: None,
            saving: false,
            error: None,
            models: Vec::new(),
            configured: None,
            picker,
            adding: false,
            generation: 0,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this.load_models(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let reply = self
            .api
            .call(Method::DefaultsGet, json!({ "scope": { "scope": "user" } }));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(value) => {
                        this.stored = parse_stored(&value);
                        this.error = this
                            .stored
                            .is_none()
                            .then(|| "Creation preferences unavailable.".to_string());
                    }
                    Err(error) => {
                        this.stored = None;
                        this.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_models(&mut self, cx: &mut Context<Self>) {
        let models = self.api.call(Method::ModelList, json!({}));
        let providers = self.api.call(Method::ProvidersList, json!({}));
        cx.spawn(async move |this, cx| {
            let (models, providers) = (models.await, providers.await);
            let _ = this.update(cx, |this, cx| {
                if let Ok(value) = models {
                    this.models =
                        serde_json::from_value(value["models"].clone()).unwrap_or_default();
                }
                if let Ok(value) = providers {
                    this.configured = Some(
                        value["providers"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|p| p["configured"] == true)
                            .filter_map(|p| p["provider"].as_str().map(str::to_string))
                            .collect(),
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The real models of connected providers.
    fn available(&self) -> Vec<&ModelInfo> {
        usable_models(&self.models, self.configured.as_ref(), &[])
            .into_iter()
            .filter(|m| m.faux != Some(true))
            .collect()
    }

    fn scoped(&self) -> Vec<ModelRef> {
        self.pending
            .clone()
            .or_else(|| self.stored.as_ref().map(|s| s.scoped.clone()))
            .unwrap_or_default()
    }

    fn addable(&self) -> Vec<&ModelInfo> {
        let scoped = self.scoped();
        self.available()
            .into_iter()
            .filter(|m| {
                !scoped
                    .iter()
                    .any(|s| s.provider == m.provider && s.model_id == m.model_id)
            })
            .collect()
    }

    fn add(&mut self, model: ModelRef, cx: &mut Context<Self>) {
        let mut next = self.scoped();
        if !next.contains(&model) {
            next.push(model);
            self.commit(next, cx);
        }
    }

    fn remove(&mut self, model: &ModelRef, cx: &mut Context<Self>) {
        let mut next = self.scoped();
        next.retain(|m| m != model);
        self.commit(next, cx);
    }

    fn commit(&mut self, next: Vec<ModelRef>, cx: &mut Context<Self>) {
        self.pending = Some(next);
        self.flush(cx);
        cx.notify();
    }

    /// Saves what is pending against what is stored, then reads again. A
    /// refused save drops the changes and says so.
    fn flush(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let (Some(next), Some(stored)) = (self.pending.clone(), &self.stored) else {
            self.pending = None;
            return;
        };
        let list: Vec<Value> = next
            .iter()
            .map(|m| json!({ "provider": m.provider, "modelId": m.model_id }))
            .collect();
        let params = json!({
            "scope": { "scope": "user" },
            "expectedRevision": stored.revision,
            "expectedDigest": stored.digest,
            "changes": { "scopedModels": list },
            "resets": [],
        });
        self.saving = true;
        let save = self.api.call(Method::DefaultsSave, params);
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let saved = save.await;
            let read = api
                .call(Method::DefaultsGet, json!({ "scope": { "scope": "user" } }))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                // Reads started before this one are stale now.
                this.generation += 1;
                this.stored = read.ok().as_ref().and_then(parse_stored);
                let error = match saved {
                    Ok(value) if value["status"] != "saved" => Some(format!(
                        "Creation preferences {}. Refresh and try again.",
                        value["status"].as_str().unwrap_or_default()
                    )),
                    Ok(_) => None,
                    Err(error) => Some(error),
                };
                if error.is_some() || this.pending.as_ref() == Some(&next) {
                    this.pending = None;
                } else {
                    this.flush(cx);
                }
                this.error = error;
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.adding = !self.adding;
        if self.adding {
            let sections = model_sections(&self.addable(), None, None);
            self.picker.update(cx, |picker, cx| {
                picker.set_sections(sections, cx);
                picker.reset(cx);
                picker.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn add_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let trigger = Button::new("scoped-model-add", "Add model")
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .icon(IconName::Plus)
            .selected(self.adding)
            .disabled(self.stored.is_none() || self.addable().is_empty())
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_picker(window, cx)),
            );
        Popover::new("scoped-model-add-popover", trigger)
            .placement(PopoverPlacement::BelowEnd)
            .when(self.adding, |p| p.content(self.picker.clone()))
            .on_dismiss(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.adding = false;
                    cx.notify();
                });
            })
            .into_any_element()
    }
}

/// Context size, image input and reasoning, in fixed cells that line up down
/// the list (the web's `ModelCapabilities`).
fn capabilities(id: &str, model: &ModelInfo, cx: &App) -> AnyElement {
    let context = if model.context_window > 0 {
        let output = if model.max_output_tokens > 0 {
            format!(" · max output {}", compact_tokens(model.max_output_tokens))
        } else {
            String::new()
        };
        format!(
            "Context window: {} tokens{output}",
            compact_tokens(model.context_window)
        )
    } else {
        "Context window unknown".to_string()
    };
    let size = if model.context_window > 0 {
        compact_tokens(model.context_window)
    } else {
        "—".to_string()
    };
    let vision = model.input.iter().any(|i| i.to_string() == "image");
    let levels: Vec<String> = model
        .supported_thinking_levels
        .iter()
        .map(|l| l.to_string())
        .collect();
    let reasoning = levels.iter().any(|l| l != "off");
    let cell = |part: &str, label: String, icon: IconName, color: TextColor| {
        let tip = label.clone();
        div()
            .id(SharedString::from(format!("{id}-{part}")))
            .role(Role::Image)
            .aria_label(SharedString::from(label))
            .tooltip(Tooltip::text(tip))
            .child(Icon::new(icon).size(IconSize::Small).color(color))
    };
    let empty = || div().size(IconSize::Small.rems());
    let muted = cx.theme().colors.text.muted;
    h_flex()
        .gap_2()
        .text_color(muted)
        .child(
            div()
                .id(SharedString::from(format!("{id}-context")))
                .role(Role::Label)
                .aria_label(SharedString::from(context.clone()))
                .tooltip(Tooltip::text(context))
                .w_12()
                .flex()
                .justify_end()
                .child(size),
        )
        .child(if vision {
            cell(
                "vision",
                "Accepts image input".into(),
                IconName::Image,
                TextColor::Status(Tone::Info),
            )
            .into_any_element()
        } else {
            empty().into_any_element()
        })
        .child(if reasoning {
            cell(
                "reasoning",
                format!("Reasoning: {}", levels.join(", ")),
                IconName::Brain,
                TextColor::Accent,
            )
            .into_any_element()
        } else {
            empty().into_any_element()
        })
        .into_any_element()
}

impl SettingsPage for ModelsPage {
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        PageHeader {
            actions: vec![self.add_action(cx)],
            ..PageHeader::default()
        }
    }

    fn blocks(
        &mut self,
        _item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Blocks {
        let mut blocks: Blocks = Vec::new();
        if let Some(error) = &self.error {
            let callout = Callout::new("scoped-error", Tone::Destructive, error.clone());
            blocks.push(("error", callout.into_any_element()));
        }
        if self.configured.is_some() && self.available().is_empty() {
            let callout = Callout::new(
                "scoped-none",
                Tone::Info,
                "Authenticate a provider before choosing scoped models.",
            );
            blocks.push(("list", callout.into_any_element()));
            return blocks;
        }
        if self.stored.is_none() || self.configured.is_none() {
            if self.error.is_none() {
                let loading = div()
                    .text_color(cx.theme().colors.text.muted)
                    .child("Loading…");
                blocks.push(("list", loading.into_any_element()));
            }
            return blocks;
        }
        let scoped = self.scoped();
        let available = self.available();
        let groups = scoped_groups(&scoped, &available);
        if groups.is_empty() {
            let empty = EmptyState::new(
                "Every model is offered",
                "Add the models you use and the composer lists only those.",
            )
            .icon(IconName::ListChecks)
            .card();
            blocks.push(("list", empty.into_any_element()));
            return blocks;
        }
        let weak = cx.weak_entity();
        let list = v_flex()
            .w_full()
            .gap_5()
            .children(groups.into_iter().map(|group| {
                let mut label = GroupLabel::new(group.label.clone()).count(group.rows.len());
                if group.id == "unavailable" {
                    label = label.icon(IconName::TriangleAlert);
                }
                let rows = group.rows.into_iter().map(|row| {
                    let ModelRef { provider, model_id } = row.selection.clone();
                    let id = format!("scoped-{provider}-{model_id}");
                    let title = row.model.map_or_else(|| model_id.clone(), model_name);
                    let remove = {
                        let (weak, selection) = (weak.clone(), row.selection.clone());
                        IconButton::new(
                            SharedString::from(format!("remove-{id}")),
                            IconName::X,
                            "Remove from scoped models",
                        )
                        .tooltip(None)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            weak.update(cx, |this, cx| this.remove(&selection, cx)).ok();
                        })
                    };
                    let item = PageItem::new(id.clone(), title)
                        .leading(Icon::new(provider_icon(&provider, &model_id)))
                        .action(remove)
                        .no_chevron();
                    match row.model {
                        Some(model) => item
                            .summary(model.model_id.clone())
                            .meta(capabilities(&id, model, cx)),
                        None => item.problem(format!(
                            "{provider} no longer offers it; the composer ignores it"
                        )),
                    }
                });
                v_flex().w_full().gap_1p5().child(label.flush()).child(
                    PageList::new(
                        SharedString::from(format!("scoped-{}", group.id)),
                        group.label,
                    )
                    .rows(rows),
                )
            }));
        blocks.push(("list", list.into_any_element()));
        blocks
    }

    fn ready(&self, _cx: &App) -> bool {
        self.stored.is_some() && self.configured.is_some()
    }
}
