//! Settings › Providers (the web's `ProvidersSettingsPage` and its four
//! sections).

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, IntoElement,
    ParentElement, SharedString, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_client::contracts::ModelInfo;
use nerve_ui::components::{
    Callout, Confirm, ConfirmDialog, EmptyState, PageItem, PageList, Picker, PickerEvent,
    PickerItem, PickerMode, PickerSection, Popover, PopoverPlacement, SettingsSection,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::add_dialog::AddProviderDialog;
use super::auth::{
    DialogKind, Provider, available_for_dialog, provider_choices, search_keywords,
    subscription_label,
};
use super::custom_dialog::CustomProviderDialog;
use super::model_dialog::{Eligible, ModelDialog};
use crate::hub::HubEvent;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};

type Blocks = Vec<(&'static str, AnyElement)>;

/// What the page shows of the daemon.
#[derive(Default)]
struct Data {
    providers: Option<Vec<Provider>>,
    /// The custom providers and model definitions, as stored.
    custom: Vec<Value>,
    definitions: Vec<Value>,
    catalog_loaded: bool,
    /// Providers that have a real model in `model.list`.
    model_providers: HashSet<String>,
}

pub struct ProvidersPage {
    api: Rc<dyn SettingsApi>,
    data: Data,
    load_error: Option<String>,
    action_error: Option<String>,
    chooser: Entity<Picker>,
    choosing: Option<DialogKind>,
    generation: u64,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for ProvidersPage {}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn leading(provider: &str) -> Icon {
    Icon::new(provider_icon(provider, ""))
}

impl ProvidersPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (hub, api) = {
            let documents = ctx.documents.read(cx);
            (documents.hub().clone(), documents.api())
        };
        let chooser = cx.new(|cx| {
            Picker::new("provider-choices", PickerMode::Single, window, cx)
                .searchable("Search providers…", window, cx)
                .width(rems(24.))
                .max_list_height(rems(18.))
        });
        let subscriptions = vec![
            cx.subscribe_in(&chooser, window, Self::on_chooser),
            cx.subscribe(
                &hub,
                |this: &mut Self, _, event: &HubEvent, cx| match event {
                    HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx),
                    HubEvent::WorkbenchNotice { event_type, .. }
                        if matches!(
                            event_type.as_str(),
                            "providers.catalog_changed" | "auth.providers_changed"
                        ) =>
                    {
                        this.load(cx)
                    }
                    _ => {}
                },
            ),
        ];
        let mut this = Self {
            api,
            data: Data::default(),
            load_error: None,
            action_error: None,
            chooser,
            choosing: None,
            generation: 0,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let providers = self.api.call(Method::ProvidersList, json!({}));
        let catalog = self.api.call(Method::CatalogGet, json!({}));
        let models = self.api.call(Method::ModelList, json!({}));
        cx.spawn(async move |this, cx| {
            let (providers, catalog, models) = (providers.await, catalog.await, models.await);
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.load_error = None;
                match providers {
                    Ok(value) => {
                        this.data.providers = serde_json::from_value(value["providers"].clone())
                            .map_err(|e| this.load_error = Some(e.to_string()))
                            .ok();
                    }
                    Err(error) => this.load_error = Some(error),
                }
                match catalog {
                    Ok(value) => {
                        let list = |key: &str| value[key].as_array().cloned().unwrap_or_default();
                        this.data.custom = list("providers");
                        this.data.definitions = list("models");
                        this.data.catalog_loaded = true;
                    }
                    Err(error) => this.load_error = Some(error),
                }
                if let Ok(value) = models {
                    let models: Vec<ModelInfo> =
                        serde_json::from_value(value["models"].clone()).unwrap_or_default();
                    this.data.model_providers = models
                        .into_iter()
                        .filter(|m| m.faux != Some(true))
                        .map(|m| m.provider)
                        .collect();
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn reload(weak: WeakEntity<Self>) -> impl Fn(&mut App) + 'static {
        move |cx| {
            weak.update(cx, |this, cx| this.load(cx)).ok();
        }
    }

    fn providers(&self) -> &[Provider] {
        self.data.providers.as_deref().unwrap_or_default()
    }

    fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers().iter().find(|p| p.provider == id)
    }

    fn custom_ids(&self) -> HashSet<&str> {
        self.data.custom.iter().map(|p| text(p, "id")).collect()
    }

    /// A removal the user confirmed.
    fn remove(&mut self, method: Method, params: Value, cx: &mut Context<Self>) {
        self.action_error = None;
        let reply = self.api.call(method, params);
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.action_error = result.err();
                this.load(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm(
        &self,
        confirm: Confirm,
        method: Method,
        params: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.weak_entity();
        ConfirmDialog::open(
            confirm,
            move |_, cx| {
                let params = params.clone();
                weak.update(cx, |this, cx| this.remove(method, params, cx))
                    .ok();
            },
            window,
            cx,
        );
    }

    fn trash(
        id: String,
        label: &'static str,
        icon: IconName,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> IconButton {
        IconButton::new(SharedString::from(id), icon, label)
            .tooltip(None)
            .size(ControlSize::Small)
            .on_click(move |_, window, cx| on_click(window, cx))
    }

    // ── Choosing a provider ──────────────────────────────────────────────

    /// The providers `kind`'s button offers; custom ones keep their key on
    /// their own sub-page.
    fn available(&self, kind: DialogKind) -> Vec<&Provider> {
        let reserved = match kind {
            DialogKind::ApiKey => self.custom_ids(),
            DialogKind::OAuth => HashSet::new(),
        };
        self.providers()
            .iter()
            .filter(|p| available_for_dialog(p, kind) && !reserved.contains(p.provider.as_str()))
            .collect()
    }

    fn toggle_chooser(&mut self, kind: DialogKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.choosing.take() == Some(kind) {
            cx.notify();
            return;
        }
        self.choosing = Some(kind);
        let available = self.available(kind);
        let empty = if available.is_empty() {
            "All known providers are already connected."
        } else {
            "No matching providers."
        };
        let sections = provider_choices(&available)
            .into_iter()
            .map(|(group, providers)| {
                let items = providers
                    .into_iter()
                    .map(|p| {
                        let mut item = PickerItem::new(p.provider.clone(), p.display_name.clone())
                            .icon(provider_icon(&p.provider, ""))
                            .detail(p.provider.clone());
                        for word in search_keywords(&p.provider, &p.display_name) {
                            item = item.keyword(word);
                        }
                        if kind == DialogKind::OAuth && p.warning.is_some() {
                            item = item.badges(vec![Some((
                                IconName::TriangleAlert,
                                TextColor::Status(Tone::Warning),
                            ))]);
                        }
                        item
                    })
                    .collect();
                PickerSection::new(Some(group), items)
            })
            .collect();
        self.chooser.update(cx, |picker, cx| {
            picker.set_empty_text(empty);
            picker.set_sections(sections, cx);
            picker.reset(cx);
            picker.focus(window, cx);
        });
        cx.notify();
    }

    fn on_chooser(
        &mut self,
        _: &Entity<Picker>,
        event: &PickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PickerEvent::Confirm(id) => {
                let Some(kind) = self.choosing.take() else {
                    return;
                };
                if let Some(provider) = self.provider(id).cloned() {
                    let changed = Self::reload(cx.weak_entity());
                    AddProviderDialog::open(self.api.clone(), provider, kind, changed, window, cx);
                }
                cx.notify();
            }
            PickerEvent::Dismiss => {
                self.choosing = None;
                cx.notify();
            }
            _ => {}
        }
    }

    fn chooser_button(
        &self,
        kind: DialogKind,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.choosing == Some(kind);
        let trigger = Button::new(label, label)
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .selected(open)
            .disabled(self.data.providers.is_none())
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.toggle_chooser(kind, window, cx)
            }));
        let weak = cx.weak_entity();
        Popover::new(SharedString::from(format!("{label} choices")), trigger)
            .placement(PopoverPlacement::BelowEnd)
            .when(open, |p| p.content(self.chooser.clone()))
            .on_dismiss(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.choosing = None;
                    cx.notify();
                });
            })
            .into_any_element()
    }

    // ── Sections ─────────────────────────────────────────────────────────

    fn list_or(
        list: PageList,
        rows: Vec<PageItem>,
        title: &'static str,
        detail: &'static str,
    ) -> AnyElement {
        if rows.is_empty() {
            EmptyState::new(title, detail).card().into_any_element()
        } else {
            list.rows(rows).into_any_element()
        }
    }

    fn credentials(&self, kind: DialogKind) -> Vec<&Provider> {
        let custom = match kind {
            DialogKind::ApiKey => self.custom_ids(),
            DialogKind::OAuth => HashSet::new(),
        };
        let credential = match kind {
            DialogKind::ApiKey => "api_key",
            DialogKind::OAuth => "oauth",
        };
        let mut list: Vec<&Provider> = self
            .providers()
            .iter()
            .filter(|p| p.has(credential) && !custom.contains(p.provider.as_str()))
            .collect();
        list.sort_by_key(|p| p.display_name.to_lowercase());
        list
    }

    fn subscriptions(&self, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let rows = self
            .credentials(DialogKind::OAuth)
            .into_iter()
            .map(|p| {
                let (weak, id, name) = (weak.clone(), p.provider.clone(), p.display_name.clone());
                let logout = Self::trash(
                    format!("logout-{}", p.provider),
                    "Log out",
                    IconName::LogOut,
                    move |window, cx| {
                        let confirm = Confirm {
                            title: "Log out of provider?".into(),
                            description: Some(
                                format!(
                                    "This removes the stored subscription login for “{name}” from \
                                     the orchestrator."
                                )
                                .into(),
                            ),
                            confirm_label: "Log out".into(),
                            destructive: true,
                        };
                        let params = json!({ "provider": id });
                        weak.update(cx, |this, cx| {
                            this.confirm(confirm, Method::ProviderForget, params, window, cx)
                        })
                        .ok();
                    },
                );
                let mut row = PageItem::new(
                    format!("subscription-{}", p.provider),
                    p.display_name.clone(),
                )
                .leading(leading(&p.provider))
                .action(logout)
                .no_chevron();
                if let Some(label) = subscription_label(&p.display_name, p.oauth_name.as_deref()) {
                    row = row.summary(label);
                }
                if let Some(warning) = &p.warning {
                    row = row.problem(warning.clone());
                }
                row
            })
            .collect();
        SettingsSection::new("subscriptions", "Subscriptions")
            .action(self.chooser_button(DialogKind::OAuth, "Connect subscription", cx))
            .bare()
            .row(Self::list_or(
                PageList::new("subscription-list", "Connected subscriptions"),
                rows,
                "None connected.",
                "",
            ))
            .into_any_element()
    }

    fn api_keys(&self, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let rows = self
            .credentials(DialogKind::ApiKey)
            .into_iter()
            .map(|p| {
                let (weak, id, name) = (weak.clone(), p.provider.clone(), p.display_name.clone());
                let remove = Self::trash(
                    format!("remove-key-{}", p.provider),
                    "Remove API key",
                    IconName::Trash2,
                    move |window, cx| {
                        let confirm = Confirm {
                            title: "Remove API key?".into(),
                            description: Some(
                                format!(
                                    "This removes the stored API key for “{name}” from the \
                                     orchestrator."
                                )
                                .into(),
                            ),
                            confirm_label: "Remove".into(),
                            destructive: true,
                        };
                        let params = json!({ "provider": id });
                        weak.update(cx, |this, cx| {
                            this.confirm(confirm, Method::ProviderForget, params, window, cx)
                        })
                        .ok();
                    },
                );
                let mut row =
                    PageItem::new(format!("api-key-{}", p.provider), p.display_name.clone())
                        .leading(leading(&p.provider))
                        .action(remove)
                        .no_chevron();
                if let Some(variable) = &p.env_var {
                    row = row.summary(variable.clone()).mono(true);
                }
                row
            })
            .collect();
        SettingsSection::new("api-keys", "API keys")
            .action(self.chooser_button(DialogKind::ApiKey, "Add API key", cx))
            .bare()
            .row(Self::list_or(
                PageList::new("api-key-list", "Configured API keys"),
                rows,
                "None added.",
                "",
            ))
            .into_any_element()
    }

    fn add_button(
        &self,
        label: &'static str,
        disabled: bool,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Button {
        Button::new(label, label)
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .disabled(disabled)
            .on_click(move |_, window, cx| on_click(window, cx))
    }

    /// A sub-page's list under its Add button; the header names it.
    fn subpage(add: Button, list: AnyElement) -> AnyElement {
        v_flex()
            .w_full()
            .gap_1p5()
            .child(h_flex().justify_end().child(add))
            .child(list)
            .into_any_element()
    }

    // ── Custom providers ─────────────────────────────────────────────────

    fn has_key(&self, id: &str) -> bool {
        self.provider(id).is_some_and(|p| p.has("api_key"))
    }

    fn model_count(&self, provider: &str) -> usize {
        self.data
            .definitions
            .iter()
            .filter(|m| text(m, "provider") == provider)
            .count()
    }

    fn open_custom(&self, stored: Option<Value>, window: &mut Window, cx: &mut Context<Self>) {
        let has_key = stored.as_ref().is_some_and(|p| self.has_key(text(p, "id")));
        let changed = Self::reload(cx.weak_entity());
        // Built-in providers and those with a stored key, then custom ones.
        let listed = self.data.providers.iter().flatten();
        let taken = listed
            .map(|p| (p.provider.clone(), p.display_name.clone()))
            .chain(
                self.data
                    .custom
                    .iter()
                    .map(|p| (text(p, "id").into(), text(p, "displayName").into())),
            )
            .collect();
        CustomProviderDialog::open(
            self.api.clone(),
            stored,
            has_key,
            taken,
            changed,
            window,
            cx,
        );
    }

    fn custom_providers(&self, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let mut custom: Vec<&Value> = self.data.custom.iter().collect();
        custom.sort_by_key(|p| text(p, "displayName").to_lowercase());
        let rows = custom
            .into_iter()
            .map(|provider| {
                let id = text(provider, "id").to_string();
                let name = text(provider, "displayName").to_string();
                let edit = {
                    let (weak, stored) = (weak.clone(), provider.clone());
                    move |window: &mut Window, cx: &mut App| {
                        let stored = stored.clone();
                        weak.update(cx, |this, cx| this.open_custom(Some(stored), window, cx))
                            .ok();
                    }
                };
                let count = self.model_count(&id);
                let delete = {
                    let (weak, id, name) = (weak.clone(), id.clone(), name.clone());
                    move |window: &mut Window, cx: &mut App| {
                        let confirm = Confirm {
                            title: "Delete custom provider?".into(),
                            description: Some(
                                format!(
                                    "This removes “{name}”, its stored API key, and its {count} \
                                     model(s)."
                                )
                                .into(),
                            ),
                            confirm_label: "Delete".into(),
                            destructive: true,
                        };
                        let params = json!({ "id": id });
                        weak.update(cx, |this, cx| {
                            this.confirm(confirm, Method::CustomProviderDelete, params, window, cx)
                        })
                        .ok();
                    }
                };
                let summary = format!(
                    "{id} · {} · {} · {count} models",
                    text(provider, "api"),
                    text(provider, "baseUrl"),
                );
                let row = PageItem::new(format!("custom-{id}"), name.clone())
                    .leading(leading(&id))
                    .summary(summary)
                    .action(Self::trash(
                        format!("delete-provider-{id}"),
                        "Delete provider",
                        IconName::Trash2,
                        delete,
                    ))
                    .on_open(format!("Edit {name}"), edit.clone());
                if self.data.providers.is_none() || self.has_key(&id) {
                    row
                } else {
                    row.problem("No API key").problem_action("Add key", edit)
                }
            })
            .collect();
        let add = {
            let weak = weak.clone();
            self.add_button(
                "Add provider",
                // Without both lists a used id could not be told.
                !self.data.catalog_loaded || self.data.providers.is_none(),
                move |window, cx| {
                    weak.update(cx, |this, cx| this.open_custom(None, window, cx))
                        .ok();
                },
            )
        };
        Self::subpage(
            add,
            Self::list_or(
                PageList::new("custom-provider-list", "Custom providers"),
                rows,
                "No custom providers",
                "Add a custom provider to connect a local or self-hosted endpoint.",
            ),
        )
    }

    // ── Custom models ────────────────────────────────────────────────────

    /// Custom providers, then the built-in ones that are connected.
    fn eligible(&self) -> Vec<Eligible> {
        let custom_ids = self.custom_ids();
        let mut custom: Vec<Eligible> = self
            .data
            .custom
            .iter()
            .map(|p| Eligible {
                id: text(p, "id").to_string(),
                label: text(p, "displayName").to_string(),
                detail: "Custom provider",
            })
            .collect();
        custom.sort_by_key(|p| p.label.to_lowercase());
        let mut built_in: Vec<&Provider> = self
            .providers()
            .iter()
            .filter(|p| {
                p.configured
                    && self.data.model_providers.contains(&p.provider)
                    && !custom_ids.contains(p.provider.as_str())
            })
            .collect();
        built_in.sort_by_key(|p| p.display_name.to_lowercase());
        custom.extend(built_in.into_iter().map(|p| Eligible {
            id: p.provider.clone(),
            label: p.display_name.clone(),
            detail: if p.credential_type.as_deref() == Some("oauth") {
                "Subscription login"
            } else {
                "API key configured"
            },
        }));
        custom
    }

    fn provider_label(&self, id: &str) -> String {
        self.data
            .custom
            .iter()
            .find(|p| text(p, "id") == id)
            .map(|p| text(p, "displayName").to_string())
            .or_else(|| self.provider(id).map(|p| p.display_name.clone()))
            .unwrap_or_else(|| id.to_string())
    }

    fn open_model(&self, stored: Option<Value>, window: &mut Window, cx: &mut Context<Self>) {
        let changed = Self::reload(cx.weak_entity());
        ModelDialog::open(
            self.api.clone(),
            stored,
            self.eligible(),
            changed,
            window,
            cx,
        );
    }

    fn custom_models(&self, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let eligible = self.eligible();
        let mut definitions: Vec<&Value> = self.data.definitions.iter().collect();
        definitions.sort_by_key(|m| {
            (
                text(m, "provider").to_string(),
                text(m, "name").to_lowercase(),
            )
        });
        let ready = self.data.catalog_loaded && self.data.providers.is_some();
        let rows = definitions
            .into_iter()
            .map(|model| {
                let provider = text(model, "provider").to_string();
                let id = text(model, "modelId").to_string();
                let name = text(model, "name").to_string();
                let label = self.provider_label(&provider);
                let edit = {
                    let (weak, stored) = (weak.clone(), model.clone());
                    move |window: &mut Window, cx: &mut App| {
                        let stored = stored.clone();
                        weak.update(cx, |this, cx| this.open_model(Some(stored), window, cx))
                            .ok();
                    }
                };
                let delete = {
                    let (weak, provider, id, name) =
                        (weak.clone(), provider.clone(), id.clone(), name.clone());
                    move |window: &mut Window, cx: &mut App| {
                        let confirm = Confirm {
                            title: "Delete model?".into(),
                            description: Some(
                                format!("This removes “{name}” ({id}) from the catalog.").into(),
                            ),
                            confirm_label: "Delete".into(),
                            destructive: true,
                        };
                        let params = json!({ "provider": provider, "modelId": id });
                        weak.update(cx, |this, cx| {
                            this.confirm(confirm, Method::ModelDelete, params, window, cx)
                        })
                        .ok();
                    }
                };
                let reasoning = if model["reasoning"] == true {
                    " · Reasoning"
                } else {
                    ""
                };
                let row = PageItem::new(format!("model-{provider}-{id}"), name.clone())
                    .leading(leading(&provider))
                    .summary(format!("{label} · {id}{reasoning}"))
                    .action(Self::trash(
                        format!("delete-model-{provider}-{id}"),
                        "Delete model",
                        IconName::Trash2,
                        delete,
                    ))
                    .on_open(format!("Edit {name}"), edit.clone());
                if !ready || eligible.iter().any(|p| p.id == provider) {
                    row
                } else {
                    row.problem(format!("Unavailable: {label} is not authenticated"))
                        .problem_action("Edit", edit)
                }
            })
            .collect();
        let add = {
            let weak = weak.clone();
            self.add_button(
                "Add model",
                !ready || eligible.is_empty(),
                move |window, cx| {
                    weak.update(cx, |this, cx| this.open_model(None, window, cx))
                        .ok();
                },
            )
        };
        let detail = if eligible.is_empty() {
            "Authenticate a provider before adding custom models."
        } else {
            "Add a model to expose it in the composer picker."
        };
        Self::subpage(
            add,
            Self::list_or(
                PageList::new("custom-model-list", "Custom models"),
                rows,
                "No custom models",
                detail,
            ),
        )
    }
}

impl SettingsPage for ProvidersPage {
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> PageHeader {
        PageHeader::default()
    }

    fn blocks(
        &mut self,
        item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Blocks {
        let mut blocks: Blocks = Vec::new();
        for (id, error) in [
            ("load-error", &self.load_error),
            ("action-error", &self.action_error),
        ] {
            if let Some(error) = error {
                let callout = Callout::new(id, Tone::Destructive, error.clone());
                blocks.push((id, callout.into_any_element()));
            }
        }
        if self.data.providers.is_none() && self.load_error.is_none() {
            let loading = div()
                .text_color(cx.theme().colors.text.muted)
                .child("Loading…");
            blocks.push(("loading", loading.into_any_element()));
            return blocks;
        }
        match item {
            Some("custom-providers") => {
                blocks.push(("custom-providers", self.custom_providers(cx)))
            }
            Some("custom-models") => blocks.push(("custom-models", self.custom_models(cx))),
            _ => {
                blocks.push(("subscriptions", self.subscriptions(cx)));
                blocks.push(("api-keys", self.api_keys(cx)));
            }
        }
        blocks
    }

    fn ready(&self, _cx: &App) -> bool {
        self.data.providers.is_some()
    }
}
