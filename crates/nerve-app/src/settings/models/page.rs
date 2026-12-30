//! Settings › Models: the models the composer offers, each with what uses it.
//! It shows and changes the user's settings; projects have their own pages.

use std::collections::{HashSet, VecDeque};

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, IntoElement, SharedString,
    Subscription, Task, WeakEntity, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::ModelInfo;
use nerve_ui::components::{
    Callout, EmptyState, Picker, PickerEvent, PickerMode, Popover, PopoverPlacement,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::list::use_icon;
use super::save::Batch;
use super::setup::{Choice, ListChange, Setup, Use, UseKind};
use crate::composer::settings::{ModelRef, ThinkingLevel, provider_display_name};
use crate::composer::state::usable_models;
use crate::hub::HubEvent;
use crate::settings::api::Method;
use crate::settings::documents::AgentDocuments;
use crate::settings::layered::Layer;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::profiles::{Entry, Row, rows};
use crate::views::model_picker::{model_name, model_of, model_sections, reasoning_footer};

type Blocks = Vec<(&'static str, AnyElement)>;

/// The picker row that makes a profile follow the default model.
const FOLLOW: &str = "follow-default";

pub(super) fn models_of(value: &Value) -> Vec<ModelRef> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(ModelRef::from_json)
        .collect()
}

pub(super) fn model_ref(model: &ModelInfo) -> ModelRef {
    ModelRef {
        provider: model.provider.clone(),
        model_id: model.model_id.clone(),
    }
}

/// What a popover of the page is open for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Open {
    /// Another model or level for a use.
    Use(String),
    /// What this model should be used for.
    Assign(ModelRef),
    /// The level the use gets with the model.
    Level(ModelRef, String),
    Add,
}

pub struct ModelsPage {
    pub(super) documents: Entity<AgentDocuments>,
    /// What the documents below add up to.
    pub(super) setup: Setup,
    /// `None` until read.
    profiles: Option<Vec<Row>>,
    listed: Option<Vec<ModelRef>>,
    pub(super) models: Vec<ModelInfo>,
    configured: Option<HashSet<String>>,
    error: Option<String>,
    /// The places the last change could not be saved in.
    failed: Vec<String>,
    /// Waiting for the running save, with the notice to show once done.
    queue: VecDeque<(Batch, Option<String>)>,
    saving: bool,
    pub(super) open: Option<Open>,
    picker: Entity<Picker>,
    targets: Entity<Picker>,
    levels: Entity<Picker>,
    /// Every profile that follows the default is shown.
    pub(super) expanded: bool,
    /// The model one use moved away from, and the one it moved to.
    offer: Option<(ModelRef, ModelRef)>,
    done: Option<String>,
    generation: u64,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for ModelsPage {}

impl ModelsPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let hub = documents.read(cx).hub().clone();
        let page = cx.weak_entity();
        let picker = cx.new(|cx| {
            Picker::new("models-picker", PickerMode::Single, window, cx)
                .title("Model")
                .searchable("Search models", window, cx)
                .width(rems(20.))
                .max_list_height(rems(18.))
                .empty_text("No models match.")
                .footer(move |_, cx| {
                    page.upgrade().map_or_else(
                        || div().into_any_element(),
                        |page| page.read(cx).level_footer(page.downgrade()),
                    )
                })
        });
        let targets = cx.new(|cx| {
            Picker::new("models-targets", PickerMode::Single, window, cx)
                .title("Use for")
                .dismiss_on_confirm(false)
                .searchable("Search agents", window, cx)
                .width(rems(20.))
                .max_list_height(rems(18.))
                .empty_text("No agents match.")
        });
        let levels = cx.new(|cx| {
            let mut picker = Picker::new("models-levels", PickerMode::Single, window, cx)
                .title("Reasoning level")
                .width(rems(20.));
            picker.set_back(true, cx);
            picker
        });
        let mut subscriptions: Vec<Subscription> = [&picker, &targets, &levels]
            .map(|picker| cx.subscribe_in(picker, window, Self::on_picker))
            .into();
        subscriptions.push(cx.observe(&documents, |this, _, cx| {
            this.sync(cx);
            cx.notify()
        }));
        subscriptions.push(cx.subscribe(&hub, |this: &mut Self, _, event, cx| {
            match event {
                HubEvent::Connected
                | HubEvent::WorkbenchConnected
                | HubEvent::ConversationDefaultsChanged => this.load(cx).detach(),
                HubEvent::WorkbenchNotice { event_type, .. }
                    if ["agentProfiles.", "providers.", "auth."]
                        .iter()
                        .any(|p| event_type.starts_with(p))
                        || event_type == "configuration.decided" =>
                {
                    this.load(cx).detach()
                }
                _ => {}
            }
        }));
        let mut this = Self {
            documents,
            setup: Setup::default(),
            profiles: None,
            listed: None,
            models: Vec::new(),
            configured: None,
            error: None,
            failed: Vec::new(),
            queue: VecDeque::new(),
            saving: false,
            open: None,
            picker,
            targets,
            levels,
            expanded: false,
            offer: None,
            done: None,
            generation: 0,
            _subscriptions: subscriptions,
        };
        this.load(cx).detach();
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) -> Task<()> {
        self.generation += 1;
        let generation = self.generation;
        let api = self.documents.read(cx).api();
        let scope = json!({ "scope": { "scope": "user" } });
        let defaults = api.call(Method::DefaultsGet, scope.clone());
        let profiles = api.call(Method::ProfilesList, scope);
        let models = api.call(Method::ModelList, json!({}));
        let providers = api.call(Method::ProvidersList, json!({}));
        cx.spawn(async move |this, cx| {
            let (defaults, profiles) = (defaults.await, profiles.await);
            let (models, providers) = (models.await, providers.await);
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.error = None;
                match defaults {
                    Ok(value) if value["status"] == "available" => {
                        this.listed = Some(models_of(&value["effective"]["scopedModels"]));
                    }
                    Ok(_) => this.error = Some("Your model list can't be read.".into()),
                    Err(error) => this.error = Some(error),
                }
                match profiles {
                    Ok(value) => {
                        let entries: Vec<Entry> = serde_json::from_value(value["profiles"].clone())
                            .inspect_err(|e| tracing::warn!("agentProfiles.list: {e}"))
                            .unwrap_or_default();
                        this.profiles = Some(rows(&entries, None, None));
                    }
                    Err(error) => this.error = Some(error),
                }
                match models {
                    Ok(value) => {
                        this.models =
                            serde_json::from_value(value["models"].clone()).unwrap_or_default();
                    }
                    Err(error) => this.error = Some(error),
                }
                match providers {
                    Ok(value) => {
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
                    Err(error) => this.error = Some(error),
                }
                this.sync(cx);
                cx.notify();
            });
        })
    }

    /// Adds the read documents up again.
    fn sync(&mut self, cx: &App) {
        let documents = self.documents.read(cx);
        let settings = documents.overrides(Layer::User).unwrap_or(&Value::Null);
        self.setup = Setup::new(
            settings,
            self.profiles.as_deref().unwrap_or_default(),
            self.listed.clone().unwrap_or_default(),
        );
    }

    /// Everything the page shows is read.
    fn loaded(&self) -> bool {
        self.listed.is_some() && self.profiles.is_some() && self.configured.is_some()
    }

    /// The user's settings file is not trusted, so nothing here can be saved.
    pub(super) fn locked(&self, cx: &App) -> bool {
        self.documents.read(cx).user_locked()
    }

    pub(super) fn info(&self, model: &ModelRef) -> Option<&ModelInfo> {
        usable_models(&self.models, self.configured.as_ref(), &[])
            .into_iter()
            .find(|m| m.provider == model.provider && m.model_id == model.model_id)
    }

    /// The models that can be listed and chosen: of connected providers, and
    /// not a development stand-in.
    pub(super) fn offered(&self) -> Vec<&ModelInfo> {
        usable_models(&self.models, self.configured.as_ref(), &[])
            .into_iter()
            .filter(|m| m.faux != Some(true))
            .collect()
    }

    /// The model's name, also while its provider is not connected.
    pub(super) fn name(&self, model: &ModelRef) -> String {
        self.models
            .iter()
            .find(|m| m.provider == model.provider && m.model_id == model.model_id)
            .map_or_else(|| model.model_id.clone(), model_name)
    }

    /// Why the model cannot run.
    pub(super) fn problem(&self, model: &ModelRef) -> Option<String> {
        if self.info(model).is_some() {
            return None;
        }
        let known = self
            .models
            .iter()
            .any(|m| m.provider == model.provider && m.model_id == model.model_id);
        Some(if known {
            format!(
                "{} is not connected",
                provider_display_name(&model.provider)
            )
        } else {
            "No longer available".to_string()
        })
    }

    /// The model's reasoning levels; empty when it is unavailable.
    pub(super) fn levels_of(&self, model: &ModelRef) -> Vec<ThinkingLevel> {
        self.info(model)
            .into_iter()
            .flat_map(|m| &m.supported_thinking_levels)
            .filter_map(|level| ThinkingLevel::from_key(&level.to_string()))
            .collect()
    }

    /// `level` as `model` runs it.
    pub(super) fn fitted(&self, level: ThinkingLevel, model: &ModelRef) -> ThinkingLevel {
        match self.levels_of(model) {
            levels if levels.is_empty() => level,
            levels => level.clamp_to(&levels),
        }
    }

    /// The level a use runs with.
    pub(super) fn level(&self, used: &Use) -> ThinkingLevel {
        let level = self.setup.level(used);
        match self.setup.model(used) {
            Some(model) => self.fitted(level, &model),
            None => level,
        }
    }

    // ---------- saving ----------

    pub(super) fn save(&mut self, batch: Batch, done: Option<String>, cx: &mut Context<Self>) {
        self.done = None;
        self.failed.clear();
        self.queue.push_back((batch, done));
        self.flush(cx);
        cx.notify();
    }

    /// Saves one batch after another, each against what the last one left.
    fn flush(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some((batch, done)) = self.queue.pop_front() else {
            return;
        };
        self.saving = true;
        let write = self.write(batch, cx);
        cx.spawn(async move |this, cx| {
            let failed = write.await;
            let Ok(load) = this.update(cx, |this, cx| this.load(cx)) else {
                return;
            };
            load.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                if failed.is_empty() {
                    this.done = done;
                }
                this.failed.extend(failed);
                this.flush(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Gives one use a model, and lists the model when the list is not empty.
    fn give(&mut self, key: String, model: ModelRef, level: ThinkingLevel, cx: &mut Context<Self>) {
        let old = self.setup.find(&key).and_then(|u| u.model.clone());
        self.offer = old
            .filter(|old| {
                *old != model && self.setup.users(old).iter().any(|other| other.key != key)
            })
            .map(|old| (old, model.clone()));
        let level = Some(self.fitted(level, &model));
        let list = self.listing(&model);
        let choices = vec![(key, Choice::Model { model, level })];
        self.save(Batch { choices, list }, None, cx);
    }

    /// Adds a model in use to a list of the user's own.
    pub(super) fn listing(&self, model: &ModelRef) -> Option<ListChange> {
        let listable = self.offered().into_iter().any(|m| model_ref(m) == *model);
        (listable && !self.setup.listed.is_empty()).then(|| ListChange::Add(vec![model.clone()]))
    }

    pub(super) fn change_list(&mut self, change: ListChange, cx: &mut Context<Self>) {
        let batch = Batch {
            choices: Vec::new(),
            list: Some(change),
        };
        self.save(batch, None, cx);
    }

    /// What the Replace dialog confirmed.
    pub(super) fn replace(
        &mut self,
        from: ModelRef,
        to: ModelRef,
        keys: &[String],
        list: bool,
        cx: &mut Context<Self>,
    ) {
        let choices = keys
            .iter()
            .filter_map(|key| {
                let used = self.setup.find(key)?;
                // A level that follows the default stays that way.
                let level = used.level.map(|level| self.fitted(level, &to));
                let model = to.clone();
                Some((key.clone(), Choice::Model { model, level }))
            })
            .collect();
        let done = format!("{} replaced {}", self.name(&to), self.name(&from));
        let list = if list {
            Some(ListChange::Replace(from, to))
        } else {
            self.listing(&to)
        };
        self.offer = None;
        self.save(Batch { choices, list }, Some(done), cx);
    }

    // ---------- popovers ----------

    fn on_picker(
        &mut self,
        _: &Entity<Picker>,
        event: &PickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PickerEvent::Confirm(id) => self.choose(id, window, cx),
            PickerEvent::Dismiss => self.open = None,
            PickerEvent::Back => {
                if let Some(Open::Level(model, _)) = self.open.clone() {
                    self.toggle(Open::Assign(model), window, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn choose(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.open.clone() {
            Some(Open::Add) => {
                let Some(model) = model_of(id) else { return };
                // The first model must not hide the ones already in use.
                let mut models = if self.setup.listed.is_empty() {
                    let offered: Vec<ModelRef> =
                        self.offered().into_iter().map(model_ref).collect();
                    let mut used = self.setup.used();
                    used.retain(|m| offered.contains(m));
                    used
                } else {
                    Vec::new()
                };
                models.push(model);
                self.change_list(ListChange::Add(models), cx);
            }
            Some(Open::Assign(model)) => {
                if self.levels_of(&model).len() > 1 {
                    self.toggle(Open::Level(model, id.to_string()), window, cx);
                } else {
                    self.open = None;
                    self.give(id.to_string(), model, ThinkingLevel::Off, cx);
                }
            }
            Some(Open::Level(model, key)) => {
                if let Some(level) = ThinkingLevel::from_key(id) {
                    self.give(key, model, level, cx);
                }
            }
            Some(Open::Use(key)) if id == FOLLOW => {
                self.offer = None;
                let choices = vec![(key, Choice::Follow)];
                self.save(
                    Batch {
                        choices,
                        list: None,
                    },
                    None,
                    cx,
                );
            }
            Some(Open::Use(key)) => {
                let level = self.setup.find(&key).map(|u| self.setup.level(u));
                if let (Some(model), Some(level)) = (model_of(id), level) {
                    self.give(key, model, level, cx);
                }
            }
            None => {}
        }
    }

    pub(super) fn toggle(&mut self, open: Open, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.as_ref() == Some(&open) {
            self.open = None;
            cx.notify();
            return;
        }
        let (picker, sections) = match &open {
            Open::Assign(model) => (self.targets.clone(), vec![self.target_section(model)]),
            Open::Level(model, key) => (self.levels.clone(), self.level_sections(model, key)),
            Open::Use(_) | Open::Add => (self.picker.clone(), self.model_choices(&open)),
        };
        self.open = Some(open);
        picker.update(cx, |picker, cx| {
            picker.set_sections(sections, cx);
            picker.reset(cx);
            picker.focus(window, cx);
        });
        cx.notify();
    }

    fn target_section(&self, model: &ModelRef) -> PickerSection {
        let items = self.setup.uses.iter().map(|used| {
            PickerItem::new(used.key.clone(), used.label.clone())
                .icon(use_icon(used.kind))
                .checked(used.model.as_ref() == Some(model))
        });
        PickerSection::new(None::<SharedString>, items.collect())
    }

    fn level_sections(&self, model: &ModelRef, key: &str) -> Vec<PickerSection> {
        let Some(used) = self.setup.find(key) else {
            return Vec::new();
        };
        let current = self.fitted(self.setup.level(used), model);
        let items = self
            .levels_of(model)
            .into_iter()
            .map(|level| PickerItem::new(level.key(), level.label()).checked(level == current));
        let title = format!("{} with {}", used.label, self.name(model));
        vec![PickerSection::new(Some(title), items.collect())]
    }

    fn model_choices(&self, open: &Open) -> Vec<PickerSection> {
        let mut offered = self.offered();
        let mut sections = Vec::new();
        let mut current = None;
        match open {
            Open::Use(key) => {
                let Some(used) = self.setup.find(key) else {
                    return sections;
                };
                current = used.model.as_ref();
                if used.kind != UseKind::Default {
                    let default = self.setup.uses.first().and_then(|u| u.model.as_ref());
                    let mut follow = PickerItem::new(FOLLOW, "Same as default")
                        .icon(IconName::Star)
                        .checked(used.model.is_none());
                    if let Some(default) = default {
                        follow = follow.trailing(self.name(default));
                    }
                    sections.push(PickerSection::new(None::<SharedString>, vec![follow]));
                }
            }
            _ => offered.retain(|m| !self.setup.listed.contains(&model_ref(m))),
        }
        sections.extend(model_sections(&offered, current, None));
        sections
    }

    /// The reasoning levels of the use the picker is open for.
    fn level_footer(&self, page: WeakEntity<Self>) -> AnyElement {
        let used = match &self.open {
            Some(Open::Use(key)) => self.setup.find(key),
            _ => None,
        };
        let Some((used, model)) = used.and_then(|u| Some((u, self.setup.model(u)?))) else {
            return div().into_any_element();
        };
        let key = used.key.clone();
        reasoning_footer(
            &self.levels_of(&model),
            self.level(used),
            &self.name(&model),
            None,
            move |level, _, cx| {
                let _ = page.update(cx, |this, cx| {
                    let choices = vec![(key.clone(), Choice::Level(level))];
                    this.save(
                        Batch {
                            choices,
                            list: None,
                        },
                        None,
                        cx,
                    );
                });
            },
        )
    }

    /// Hangs the popover on its trigger. Choosing a level for "Use for"
    /// happens in the same popover as choosing what for.
    pub(super) fn with_picker(
        &self,
        open: Open,
        id: impl Into<SharedString>,
        trigger: impl IntoElement,
        placement: PopoverPlacement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picker = match (&open, &self.open) {
            (Open::Assign(model), Some(Open::Level(chosen, _))) if model == chosen => {
                Some(&self.levels)
            }
            (Open::Assign(_), Some(now)) if *now == open => Some(&self.targets),
            (_, Some(now)) if *now == open => Some(&self.picker),
            _ => None,
        };
        let page = cx.weak_entity();
        Popover::new(id.into(), trigger)
            .placement(placement)
            .when_some(picker.cloned(), |p, picker| p.content(picker))
            .on_dismiss(move |_, cx| {
                let _ = page.update(cx, |this, cx| {
                    this.open = None;
                    cx.notify();
                });
            })
            .into_any_element()
    }

    // ---------- notices ----------

    fn notices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let error = self.error.as_deref();
        if let Some(error) = error.or_else(|| self.documents.read(cx).error(Layer::User)) {
            let callout = Callout::new("models-error", Tone::Destructive, error.to_string());
            out.push(callout.into_any_element());
        }
        if !self.failed.is_empty() {
            let callout = Callout::new(
                "models-failed",
                Tone::Destructive,
                "Not everything was saved",
            )
            .text(self.failed.join(" · "));
            out.push(callout.into_any_element());
        }
        out.extend(self.offer_notice(cx));
        if let Some(done) = &self.done {
            out.push(Callout::new("models-done", Tone::Success, done.clone()).into_any_element());
        }
        out.extend(self.unlisted_notice(cx));
        out
    }

    /// Others still use the model that one use moved away from.
    fn offer_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (from, to) = self.offer.clone()?;
        // Shown once the change is saved, so it never names the changed use.
        let users = self.setup.users(&from);
        if self.saving || users.is_empty() {
            return None;
        }
        let title = format!("{} is still used by {}", self.name(&from), labels(&users));
        let replace = Button::new("models-offer-replace", "Replace there too")
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_replace(from.clone(), Some(to.clone()), window, cx)
            }));
        let dismiss = IconButton::new("models-offer-dismiss", IconName::X, "Dismiss")
            .size(ControlSize::Small)
            .on_click(cx.listener(|this, _, _, cx| {
                this.offer = None;
                cx.notify();
            }));
        Some(
            Callout::new("models-offer", Tone::Info, title)
                .action(replace)
                .action(dismiss)
                .into_any_element(),
        )
    }

    /// Models in use that a list of the user's own leaves out.
    fn unlisted(&self) -> Vec<ModelRef> {
        let offered: HashSet<(&str, &str)> = self
            .offered()
            .into_iter()
            .map(|m| (m.provider.as_str(), m.model_id.as_str()))
            .collect();
        self.setup
            .unlisted(|m| offered.contains(&(m.provider.as_str(), m.model_id.as_str())))
    }

    fn unlisted_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let missing = self.unlisted();
        let (title, text, add) = match &missing[..] {
            [] => return None,
            [model] => (
                format!("{} is in use but not in your list", self.name(model)),
                format!("Used by {}", labels(&self.setup.users(model))),
                "Add to list",
            ),
            models => (
                format!("{} models are in use but not in your list", models.len()),
                models
                    .iter()
                    .map(|m| format!("{} ({})", self.name(m), labels(&self.setup.users(m))))
                    .collect::<Vec<_>>()
                    .join(" · "),
                "Add all",
            ),
        };
        let add = Button::new("models-unlisted-add", add)
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .disabled(self.saving)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change_list(ListChange::Add(missing.clone()), cx)
            }));
        Some(
            Callout::new("models-unlisted", Tone::Warning, title)
                .text(text)
                .action(add)
                .into_any_element(),
        )
    }

    fn connect_notice(&self, cx: &mut Context<Self>) -> AnyElement {
        Callout::new(
            "models-none",
            Tone::Info,
            "Connect a provider to choose models",
        )
        .action(
            Button::new("models-providers", "Open Providers")
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PageEvent::Show("providers")))),
        )
        .into_any_element()
    }
}

fn labels(users: &[&Use]) -> String {
    let labels: Vec<&str> = users.iter().map(|u| u.label.as_str()).collect();
    labels.join(", ")
}

impl SettingsPage for ModelsPage {
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let addable = self
            .offered()
            .into_iter()
            .any(|m| !self.setup.listed.contains(&model_ref(m)));
        let trigger = Button::new("models-add", "Add model")
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .icon(IconName::Plus)
            .selected(self.open == Some(Open::Add))
            .disabled(!self.loaded() || !addable)
            .on_click(cx.listener(|this, _, window, cx| this.toggle(Open::Add, window, cx)));
        let add = self.with_picker(
            Open::Add,
            "models-add-popover",
            trigger,
            PopoverPlacement::BelowEnd,
            cx,
        );
        PageHeader {
            actions: vec![add],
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
        let mut blocks: Blocks = self.notices(cx).into_iter().map(|n| ("", n)).collect();
        if !self.loaded() {
            if self.error.is_none() {
                blocks.push(("list", EmptyState::new("Loading…", "").into_any_element()));
            }
            return blocks;
        }
        if self.offered().is_empty() {
            blocks.push(("", self.connect_notice(cx)));
        }
        let hidden = self.unlisted();
        let rows = self.setup.rows(|m| self.info(m).is_some(), &hidden);
        if !rows.is_empty() {
            blocks.push(("list", self.list(&rows, cx)));
        } else if !self.offered().is_empty() {
            let empty = EmptyState::new(
                "Every model is offered",
                "Add the models you use and the composer lists only those.",
            )
            .icon(IconName::ListChecks)
            .card();
            blocks.push(("list", empty.into_any_element()));
        }
        blocks
    }

    fn ready(&self, _cx: &App) -> bool {
        self.loaded()
    }
}

#[cfg(test)]
#[path = "tests/page.rs"]
mod tests;
