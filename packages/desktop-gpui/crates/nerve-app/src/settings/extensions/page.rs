//! Settings › Extensions (the web's `ExtensionsSettingsPage`,
//! `ExtensionDetail`, `AccountsSection` and `ExtensionInstalledSections`):
//! the extensions as origin groups, and one extension with its settings,
//! features, accounts and trust.

use std::collections::{BTreeMap, HashMap, HashSet};

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable, IntoElement,
    ParentElement, Role, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
    rems,
};
use nerve_client::contracts::{ConfigurationReviewTarget, ModelInfo, TrustState};
use nerve_ui::components::{
    Badge, ButtonLike, Callout, FieldRow, PageItem, PageList, Radio, RowText, SettingsSection,
    Switch,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};
use serde_json::{Value, json};

use super::dialog::{AccountDialog, Request};
use super::fields::{Catalogs, Control};
use super::model::{Account, AccountKind, CatalogEntry, Extension, FieldType};
use super::state::{Change, Extensions};
use super::view::{self, AccountChoices, FeatureControl, FieldItem, Level};
use crate::composer::state::usable_models;
use crate::hub::{Hub, HubEvent};
use crate::settings::api::Method;
use crate::settings::documents::AgentDocuments;
use crate::settings::item_review::ItemReview;
use crate::settings::layered::{Layer, Layered, apply_layer_change};
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::state::lead_profiles;
use crate::settings::ui::{
    ChangeIndicator, ColumnLabels, LayerRow, LayerSwitches, Origin, OriginGroup, SplitColumns,
    file_review_callout, layer_enabled_table,
};
use crate::trust::{TrustDecisionActions, TrustStateBadge};

type Blocks = Vec<(&'static str, AnyElement)>;

struct FieldInput {
    area: Entity<TextArea>,
    _subscriptions: [Subscription; 2],
}

pub struct ExtensionsPage {
    hub: Entity<Hub>,
    documents: Entity<AgentDocuments>,
    pub(super) state: Entity<Extensions>,
    pub(super) catalogs: Catalogs,
    /// Text and number fields by level, extension and key.
    inputs: HashMap<(Level, String, String), FieldInput>,
    advanced: HashSet<String>,
    /// The decision on the open installed extension, to revoke it.
    trusted: Option<(String, Entity<ItemReview>, Subscription)>,
    /// Accounts whose last Retry could not run.
    unchecked: HashSet<String>,
    reloaded: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for ExtensionsPage {}

fn layer(level: Level) -> Layer {
    match level {
        Level::User => Layer::User,
        Level::Project => Layer::Project,
    }
}

fn level(layer: Layer) -> Level {
    match layer {
        Layer::User => Level::User,
        Layer::Project => Level::Project,
    }
}

fn locked(extensions: &Extensions) -> bool {
    extensions.project_id().is_some()
        && extensions
            .view()
            .and_then(|v| v.file.trust_state.as_deref())
            .is_some_and(|s| s != "trusted")
}

fn origin_of(source: &str) -> Origin {
    match source {
        "project" => Origin::Project,
        "user" => Origin::User,
        _ => Origin::Builtin,
    }
}

fn mark(off: bool) -> Icon {
    let icon = Icon::new(IconName::Blocks);
    if off {
        icon.color(TextColor::Muted)
    } else {
        icon
    }
}

impl ExtensionsPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let (hub, api, project) = {
            let documents = documents.read(cx);
            (
                documents.hub().clone(),
                documents.api(),
                documents.project_id().map(str::to_string),
            )
        };
        let state = cx.new(|cx| Extensions::new(api, project, cx));
        let subscriptions = vec![
            cx.observe(&state, |this: &mut Self, state, cx| {
                // Opening the page reads the installed extensions again, once.
                if !this.reloaded && state.read(cx).view().is_some() {
                    this.reloaded = true;
                    state.update(cx, |state, cx| state.reload_installed(cx));
                }
                cx.notify();
            }),
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.subscribe(&hub, |this: &mut Self, _, event: &HubEvent, cx| {
                let changed = match event {
                    HubEvent::Connected => true,
                    HubEvent::WorkbenchNotice { event_type, .. } => matches!(
                        event_type.as_str(),
                        "extensions.changed"
                            | "accounts.changed"
                            | "accounts.health_changed"
                            | "settings.updated"
                            | "configuration.decided"
                    ),
                    _ => false,
                };
                if changed {
                    this.state.update(cx, |state, cx| state.load(cx));
                    this.load_catalogs(cx);
                }
            }),
        ];
        let this = Self {
            hub,
            documents,
            state,
            catalogs: Catalogs::default(),
            inputs: HashMap::new(),
            advanced: HashSet::new(),
            trusted: None,
            unchecked: HashSet::new(),
            reloaded: false,
            _subscriptions: subscriptions,
        };
        this.load_catalogs(cx);
        this
    }

    fn load_catalogs(&self, cx: &mut Context<Self>) {
        let api = self.documents.read(cx).api();
        let scope = match self.documents.read(cx).project_id() {
            Some(id) => json!({ "scope": "project", "projectId": id }),
            None => json!({ "scope": "user" }),
        };
        let models = api.call(Method::ModelList, json!({}));
        let providers = api.call(Method::ProvidersList, json!({}));
        let rule_sets = api.call(Method::RuleSetList, json!({}));
        let profiles = api.call(Method::ProfilesList, json!({ "scope": scope }));
        cx.spawn(async move |this, cx| {
            let (models, providers) = (models.await, providers.await);
            let (rule_sets, profiles) = (rule_sets.await, profiles.await);
            let _ = this.update(cx, |this, cx| {
                if let (Ok(models), Ok(providers)) = (models, providers) {
                    let models: Vec<ModelInfo> =
                        serde_json::from_value(models["models"].clone()).unwrap_or_default();
                    let configured = providers["providers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|p| p["configured"] == true)
                        .filter_map(|p| p["provider"].as_str().map(str::to_string))
                        .collect();
                    this.catalogs.models = usable_models(&models, Some(&configured), &[])
                        .into_iter()
                        .filter(|m| m.faux != Some(true))
                        .cloned()
                        .collect();
                }
                if let Ok(value) = rule_sets {
                    this.catalogs.rule_sets = value["ruleSets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|r| r["id"] != "baseline" && r["enabled"] == true)
                        .filter_map(|r| {
                            Some((r["id"].as_str()?.into(), r["name"].as_str()?.into()))
                        })
                        .collect();
                }
                if let Ok(value) = profiles {
                    this.catalogs.profiles = lead_profiles(&value["profiles"]);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn project_name(&self, cx: &App) -> Option<SharedString> {
        self.documents.read(cx).project_name(cx)
    }

    fn accounts(&self, cx: &App) -> (Vec<Account>, Vec<AccountKind>, AccountChoices) {
        let state = self.state.read(cx);
        let data = state.accounts();
        let visible = view::visible_accounts(&data.accounts, state.project_id());
        let choices = view::account_choices(&visible, &data.kinds);
        (
            visible.into_iter().cloned().collect(),
            data.kinds.clone(),
            choices,
        )
    }

    // ── Writes ───────────────────────────────────────────────────────────

    /// A switch or value changed at `at`: with a project, the layer rules
    /// decide which levels are written.
    pub(super) fn change(&mut self, id: &str, at: Level, change: Change, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let changes = if state.project_id().is_none() {
            vec![(Level::User, change)]
        } else {
            let Some(project) = state.extension_at(Level::Project, id) else {
                return;
            };
            // A project's own extension has no User layer.
            let user = state
                .extension_at(Level::User, id)
                .filter(|_| project.metadata.source != "project");
            let mut changes = Vec::new();
            match change {
                Change::Enabled(next) => {
                    let value = Layered {
                        builtin_default: project.metadata.enabled_by_default,
                        user: user.and_then(|u| u.stored.as_ref()?.enabled),
                        project: project.stored.as_ref().and_then(|s| s.enabled),
                    };
                    apply_layer_change(&value, layer(at), next, |to, choice| {
                        changes.push((level(to), Change::Enabled(choice)));
                    });
                }
                Change::Setting(key, next) => {
                    let value = Layered {
                        builtin_default: project
                            .field(&key)
                            .and_then(|f| f.default)
                            .unwrap_or_default(),
                        user: user.and_then(|u| u.stored_setting(&key).cloned()),
                        project: project.stored_setting(&key).cloned(),
                    };
                    apply_layer_change(&value, layer(at), next, |to, choice| {
                        changes.push((level(to), Change::Setting(key.clone(), choice)));
                    });
                }
            }
            changes
        };
        let id = id.to_string();
        self.state
            .update(cx, |state, cx| state.apply(id, changes, cx));
    }

    /// Removes one level's own value.
    fn reset(&mut self, id: &str, at: Level, key: &str, cx: &mut Context<Self>) {
        self.change(id, at, Change::Setting(key.to_string(), None), cx);
    }

    /// What was typed into a text or number field.
    fn commit(&mut self, at: Level, id: &str, key: &str, cx: &mut Context<Self>) {
        let Some(input) = self.inputs.get(&(at, id.to_string(), key.to_string())) else {
            return;
        };
        let text = input.area.read(cx).text().trim().to_string();
        let Some(extension) = self.state.read(cx).extension_at(at, id) else {
            return;
        };
        let current = extension.value(key).cloned();
        let number = extension.field(key).map(|f| f.kind) == Some(FieldType::Number);
        let next = if number {
            match view::parse_number(&text) {
                Ok(next) => next,
                // Garbage is not written; the field keeps it to be fixed.
                Err(()) => return,
            }
        } else {
            (!text.is_empty()).then(|| Value::String(text))
        };
        if next != current {
            self.change(id, at, Change::Setting(key.to_string(), next), cx);
        }
    }

    /// The input of a text or number field, showing the current value unless
    /// it is being typed into.
    fn input(
        &mut self,
        at: Level,
        extension: &Extension,
        item: &FieldItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TextArea>> {
        if !matches!(item.field.kind, FieldType::String | FieldType::Number) || !item.editable() {
            return None;
        }
        let id = extension.metadata.id.clone();
        let key = (at, id.clone(), item.key.clone());
        let value = match &item.value {
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
        if !self.inputs.contains_key(&key) {
            let placeholder = item.field.placeholder.clone().unwrap_or_else(|| {
                item.field
                    .default
                    .as_ref()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            });
            let label = item.field.label.clone();
            let area = cx.new(|cx| {
                TextArea::new(cx)
                    .single_line(true)
                    .placeholder(placeholder)
                    .accessible_name(label)
                    .tab_stop()
            });
            let (submit_id, submit_key) = (id.clone(), item.key.clone());
            let submit = cx.subscribe(&area, move |this: &mut Self, _, event, cx| {
                if matches!(event, TextAreaEvent::Submit) {
                    this.commit(at, &submit_id, &submit_key, cx);
                }
            });
            let (blur_id, blur_key) = (id, item.key.clone());
            let focus = area.focus_handle(cx);
            let blur = cx.on_blur(&focus, window, move |this, _, cx| {
                this.commit(at, &blur_id, &blur_key, cx);
            });
            self.inputs.insert(
                key.clone(),
                FieldInput {
                    area,
                    _subscriptions: [submit, blur],
                },
            );
        }
        let area = self.inputs[&key].area.clone();
        if !area.focus_handle(cx).is_focused(window) && area.read(cx).text() != value {
            area.update(cx, |area, cx| area.set_text(value, cx));
        }
        Some(area)
    }

    #[expect(clippy::too_many_arguments, reason = "one field at one level")]
    fn control(
        &mut self,
        at: Level,
        extension: &Extension,
        item: &FieldItem,
        accounts: &AccountChoices,
        disabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let input = self.input(at, extension, item, window, cx);
        Control {
            extension,
            level: at,
            item,
            accounts,
            disabled,
        }
        .render(self, input.as_ref(), cx)
    }

    // ── Shared blocks ────────────────────────────────────────────────────

    fn notices(&mut self, cx: &mut Context<Self>) -> Blocks {
        let mut blocks: Blocks = Vec::new();
        let state = self.state.read(cx);
        // The project's settings file is ignored until its content is trusted.
        if let Some(view) = state
            .view()
            .filter(|v| state.project_id().is_some() && v.file.status != "missing")
        {
            let trust = match view.file.trust_state.as_deref() {
                Some("needs_review") => Some(TrustState::NeedsReview),
                Some("declined") => Some(TrustState::Declined),
                Some("trusted") => Some(TrustState::Trusted),
                _ => None,
            };
            if let Some(trust) = trust {
                let decide = |trusted: bool| {
                    let state = self.state.clone();
                    move |_: &mut Window, cx: &mut App| {
                        state.update(cx, |state, cx| state.trust_project(trusted, cx))
                    }
                };
                let actions = TrustDecisionActions::new("extensions-file-trust", trust)
                    .busy(state.saving())
                    .on_trust(decide(true))
                    .on_decline(decide(false))
                    .on_revoke(decide(false));
                blocks.extend(
                    file_review_callout(
                        "extensions-file",
                        trust,
                        "This project's extension settings file",
                        "the project uses your settings and its column is locked",
                        false,
                        None,
                        true,
                        actions,
                    )
                    .map(|callout| ("", callout)),
                );
            }
        }
        let state = self.state.read(cx);
        if let Some(error) = state.error() {
            let retry = self.state.clone();
            blocks.push((
                "",
                Callout::new("extensions-error", Tone::Destructive, error.to_string())
                    .icon(IconName::TriangleAlert)
                    .action(
                        Button::new("extensions-retry", "Reload")
                            .size(ControlSize::Small)
                            .style(ButtonStyle::Outlined)
                            .on_click(move |_, _, cx| {
                                retry.update(cx, |state, cx| state.retry(cx))
                            }),
                    )
                    .into_any_element(),
            ));
        }
        let unavailable = state
            .view()
            .into_iter()
            .flat_map(|v| &v.diagnostics)
            .filter(|d| d.code == "file-unavailable");
        for (index, diagnostic) in unavailable.enumerate() {
            blocks.push((
                "",
                Callout::new(
                    ("extensions-file-unavailable", index),
                    Tone::Destructive,
                    diagnostic.message.clone(),
                )
                .into_any_element(),
            ));
        }
        blocks
    }

    // ── List ─────────────────────────────────────────────────────────────

    /// The enable switches of one extension. `user` is absent for a
    /// project's own.
    fn switches(
        &self,
        id: &str,
        name: &str,
        source: &str,
        loaded: bool,
        cx: &mut Context<Self>,
    ) -> LayerSwitches {
        let state = self.state.read(cx);
        let project = state.project_id().is_some();
        let user = state.user_view().and_then(|v| v.extension(id));
        let user_on = source != "project" && user.is_some_and(|e| e.enabled.value);
        let own = state
            .view()
            .filter(|_| project && loaded)
            .and_then(|v| v.extension(id));
        let pinned = own
            .or(user)
            .is_some_and(|e| e.enabled.source.locked || e.read_only);
        let mut switches = LayerSwitches::new(format!("extension-{id}"), name.to_string(), user_on)
            .project_only(source == "project")
            .pending(!loaded)
            .disabled(state.saving() || pinned)
            .locked(locked(state));
        if let Some(project_name) = self.project_name(cx).filter(|_| project) {
            let value = own.map_or(user_on, |e| e.enabled.value);
            let set = own.is_some_and(|e| e.stored.as_ref().is_some_and(|s| s.enabled.is_some()))
                && !locked(state);
            switches = switches.project(project_name, value, set);
        }
        let page = cx.weak_entity();
        let id = id.to_string();
        switches.on_change(move |to, on, _, cx| {
            page.update(cx, |page, cx| {
                page.change(&id, level(to), Change::Enabled(Some(on)), cx)
            })
            .ok();
        })
    }

    fn review_target(&self, entry: &CatalogEntry, cx: &App) -> Option<ConfigurationReviewTarget> {
        let mut target = json!({ "kind": "extension", "scope": entry.source, "id": entry.id });
        match entry.source.as_str() {
            "user" => {}
            "project" => target["projectId"] = self.state.read(cx).project_id()?.into(),
            _ => return None,
        }
        serde_json::from_value(target).ok()
    }

    fn review(
        &self,
        entry: &CatalogEntry,
        cx: &App,
    ) -> Option<impl Fn(&mut Window, &mut App) + Clone + 'static> {
        let target = self.review_target(entry, cx)?;
        let hub = self.hub.clone();
        Some(move |_: &mut Window, cx: &mut App| {
            let target = target.clone();
            hub.update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
        })
    }

    fn open_item(
        id: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
        let page = cx.weak_entity();
        let id = id.to_string();
        move |_, cx| {
            let id = id.clone();
            page.update(cx, |_, cx| cx.emit(PageEvent::Open(id))).ok();
        }
    }

    fn loaded_row(&mut self, extension: &Extension, cx: &mut Context<Self>) -> PageItem {
        let (_, kinds, choices) = self.accounts(cx);
        let id = extension.metadata.id.clone();
        let name = extension.metadata.name.clone();
        let switches = self.switches(&id, &name, &extension.metadata.source, true, cx);
        let open = Self::open_item(&id, cx);
        let mut item = PageItem::new(format!("extension-row-{id}"), name.clone())
            .leading(mark(!extension.enabled.value))
            .summary(view::extension_summary(extension, &choices))
            .meta(switches)
            .on_open(format!("Open {name}"), open.clone());
        if let Some(problem) = view::extension_problem(extension) {
            item = item.problem(problem);
            if let Some(fix) = view::extension_fix(extension, &choices, &kinds) {
                item = item.problem_action(fix.label, open);
            }
        }
        item
    }

    fn entry_row(&mut self, entry: &CatalogEntry, cx: &mut Context<Self>) -> PageItem {
        let registered = self
            .state
            .read(cx)
            .view()
            .and_then(|v| v.extension(&entry.id))
            .filter(|_| entry.state == "enabled")
            .cloned();
        if let Some(extension) = registered {
            return self.loaded_row(&extension, cx);
        }
        let name = entry.name.clone().unwrap_or_else(|| entry.id.clone());
        let waiting = entry.state == "pending_consent";
        let declined = waiting && entry.trust_state.as_deref() == Some("declined");
        let switches = self.switches(&entry.id, &name, &entry.source, false, cx);
        let review = self
            .review(entry, cx)
            .filter(|_| waiting && entry.consent.is_some());
        let mut item = PageItem::new(
            format!(
                "extension-entry-{}",
                entry.path.as_deref().unwrap_or(&entry.id)
            ),
            name.clone(),
        )
        .leading(mark(true))
        .summary(view::installed_summary(entry))
        .mono(true)
        .meta(switches);
        let problem = view::installed_problem(entry).filter(|_| !declined);
        // A muted row hides its problem, and with it why the extension is off.
        item = item.muted(entry.state != "enabled" && problem.is_none());
        if let Some(problem) = problem {
            item = item.problem(problem);
            if let Some(review) = review.clone() {
                item = item.problem_action("Review", review);
            }
        }
        if declined {
            item = item.badge(TrustStateBadge::new(
                format!("extension-declined-{}", entry.id),
                TrustState::Declined,
            ));
        }
        if !waiting && let Some((label, destructive)) = view::state_badge(&entry.state) {
            let badge = Badge::new(label);
            item = item.badge(match destructive {
                Some(true) => badge.tone(Tone::Destructive),
                Some(false) => badge.tone(Tone::Warning),
                None => badge,
            });
        }
        if let Some(review) = review {
            item = item.on_open(format!("Review {name}"), review);
        }
        item
    }

    fn list(&mut self, cx: &mut Context<Self>) -> Blocks {
        let mut blocks = self.notices(cx);
        let state = self.state.read(cx);
        let Some(shown) = state.view().cloned() else {
            if state.error().is_none() {
                blocks.push((
                    "",
                    h_flex()
                        .justify_center()
                        .child(Spinner::new())
                        .into_any_element(),
                ));
            }
            return blocks;
        };
        let locked = locked(state);
        let project = state.project_id().and_then(|_| self.project_name(cx));
        let origins: &[&str] = if project.is_some() {
            &["project", "user", "builtin"]
        } else {
            &["user", "builtin"]
        };
        for origin in origins {
            let rows: Vec<PageItem> = if *origin == "builtin" {
                let builtin: Vec<Extension> = shown
                    .extensions
                    .iter()
                    .filter(|e| e.metadata.source == "builtin")
                    .cloned()
                    .collect();
                builtin.iter().map(|e| self.loaded_row(e, cx)).collect()
            } else {
                let entries: Vec<&CatalogEntry> = shown
                    .catalog
                    .iter()
                    .filter(|e| e.source == *origin)
                    .collect();
                entries.into_iter().map(|e| self.entry_row(e, cx)).collect()
            };
            let mut group = OriginGroup::new(origin_of(origin), project.clone())
                .locked(locked)
                .rows(rows);
            group = match *origin {
                "project" => group.empty(
                    "No project extensions",
                    "Add a folder under .nerve/extensions in the project.",
                    None,
                ),
                "user" => group.empty(
                    "No user extensions",
                    "Ask the agent to create one, or add a folder under agent/extensions in your \
                     Nerve home.",
                    None,
                ),
                _ => group,
            };
            blocks.push(("", group.into_any_element()));
        }
        blocks
    }

    // ── Detail ───────────────────────────────────────────────────────────

    /// The extension's view at the User level while a project is shown.
    fn inherited(&self, id: &str, cx: &App) -> Option<Extension> {
        let state = self.state.read(cx);
        state.project_id()?;
        state.user_view()?.extension(id).cloned()
    }

    #[allow(clippy::too_many_arguments)]
    fn field_row(
        &mut self,
        extension: &Extension,
        item: &FieldItem,
        context: &Detail,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = extension.metadata.id.clone();
        let mut text = RowText::new(item.field.label.clone());
        if let Some(description) = &item.field.description {
            text = text.description(description.clone());
        }
        let page = cx.weak_entity();
        let reset = |at: Level, part: &str, label: String, disabled: bool| {
            let (page, id, key) = (page.clone(), id.clone(), item.key.clone());
            ChangeIndicator::new(
                format!("extension-{id}-{key}-reset{part}"),
                label,
                move |_, cx| {
                    page.update(cx, |page, cx| page.reset(&id, at, &key, cx))
                        .ok();
                },
            )
            .disabled(disabled)
        };
        let own = if context.layered {
            Level::Project
        } else {
            Level::User
        };
        let disabled = context.busy || (context.layered && context.locked);
        let control = self.control(own, extension, item, &context.choices, disabled, window, cx);
        if !context.layered {
            if let Some(from) = context.changes.get(&item.key) {
                text = text.mark(reset(
                    own,
                    "",
                    format!("Reset to default ({from})"),
                    context.busy,
                ));
            }
            return FieldRow::new(text)
                .control(control)
                .stacked(context.narrow)
                .into_any_element();
        }
        let user_item = context
            .user_items
            .get(&item.key)
            .filter(|_| extension.metadata.source != "project")
            .cloned();
        let inherited = context.inherited.as_ref();
        let shown = |value: Option<&Value>| {
            view::display_value(&item.field, value, &context.choices, &|_| None)
                .unwrap_or_else(|| "Not set".to_string())
        };
        let user_set = inherited.is_some_and(|e| e.stored_setting(&item.key).is_some());
        let user_reset =
            (user_set && user_item.as_ref().is_some_and(FieldItem::editable)).then(|| {
                let label = format!("Reset to default ({})", shown(item.field.default.as_ref()));
                reset(Level::User, "-user", label, context.busy)
            });
        let base = user_item.as_ref().unwrap_or(item).value.as_ref();
        let project_reset = (item.set && !context.locked).then(|| {
            let label = format!("Use the User value ({})", shown(base));
            reset(Level::Project, "-project", label, context.busy)
        });
        let user = match (&user_item, inherited) {
            (Some(user_item), Some(inherited)) => self.control(
                Level::User,
                inherited,
                user_item,
                &context.choices,
                context.busy,
                window,
                cx,
            ),
            _ => div().into_any_element(),
        };
        let row = LayerRow::new(text, user)
            .project(control)
            .user_reset(user_reset)
            .project_reset(project_reset)
            .stacked(context.narrow);
        if item.field.kind == FieldType::Boolean {
            row.switches().into_any_element()
        } else {
            row.into_any_element()
        }
    }

    fn detail(
        &mut self,
        id: &str,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Blocks {
        let mut blocks = self.notices(cx);
        let state = self.state.read(cx);
        let Some(shown) = state.view() else {
            if state.error().is_none() {
                blocks.push((
                    "",
                    h_flex()
                        .justify_center()
                        .child(Spinner::new())
                        .into_any_element(),
                ));
            }
            return blocks;
        };
        let Some(extension) = shown.extension(id).cloned() else {
            blocks.push((
                "",
                nerve_ui::components::EmptyState::new(
                    "Extension not found",
                    format!("No extension is registered as “{id}”."),
                )
                .card()
                .into_any_element(),
            ));
            return blocks;
        };
        let installed = shown
            .catalog
            .iter()
            .find(|e| e.id == id && e.source == extension.metadata.source)
            .cloned();
        let locked = locked(state);
        let saving = state.saving();
        let at = match state.project_id() {
            Some(_) => Level::Project,
            None => Level::User,
        };
        let pages = state.pages_of(id);
        let inherited = self.inherited(id, cx);
        let project = self.project_name(cx);
        let layered = at == Level::Project && project.is_some() && inherited.is_some();
        let (accounts, _, choices) = self.accounts(cx);
        let detail = view::detail_layout(&extension, at);
        let user_layout = inherited
            .as_ref()
            .map(|e| view::detail_layout(e, Level::User));
        let user_items = user_layout
            .iter()
            .flat_map(|l| &l.sections)
            .flat_map(|s| s.fields.iter().chain(&s.advanced))
            .map(|item| (item.key.clone(), item.clone()))
            .collect();
        let context = Detail {
            layered,
            locked,
            busy: saving || extension.read_only,
            narrow: layout.narrow,
            changes: view::extension_changes(&extension, at, &choices, inherited.as_ref()),
            choices,
            user_items,
            inherited,
        };
        let problem = view::extension_problem(&extension);
        if layered && let Some(project) = project.clone() {
            let switches = self.switches(
                id,
                &extension.metadata.name,
                &extension.metadata.source,
                true,
                cx,
            );
            blocks.push((
                "",
                layer_enabled_table(
                    "On for every project, or only here.",
                    Some(project),
                    extension.metadata.source == "project",
                    locked,
                    switches,
                ),
            ));
        }
        if extension.read_only {
            blocks.push((
                "",
                Callout::new(
                    "extension-read-only",
                    Tone::Warning,
                    "This entry was written by a newer version of Nerve and cannot be edited here.",
                )
                .into_any_element(),
            ));
        }
        if let Some(problem) = &problem {
            blocks.push((
                "",
                Callout::new("extension-problem", Tone::Warning, "Unavailable")
                    .icon(IconName::TriangleAlert)
                    .text(problem.clone())
                    .into_any_element(),
            ));
        }
        // Account fields that are their kind's only one: the list with a
        // radio each.
        for (item, kind) in &detail.accounts {
            if let Some(kind) = extension.account_kinds.iter().find(|k| &k.kind == kind) {
                let section =
                    self.accounts_section(&extension, kind, Some(item), &accounts, &context, cx);
                blocks.push(("accounts", section));
            }
        }
        for section in &detail.sections {
            let mut card = SettingsSection::new(
                SharedString::from(format!("extension-section-{}", section.id)),
                section.title.clone(),
            )
            .divided();
            if let Some(description) = &section.description {
                card = card.description(description.clone());
            }
            if layered
                && !layout.narrow
                && let Some(project) = project.clone()
            {
                card = card.above(SplitColumns::new(project, locked));
            }
            for item in &section.fields {
                card = card.row(self.field_row(&extension, item, &context, window, cx));
            }
            if !section.advanced.is_empty() {
                let key = format!("{id}/{}", section.id);
                let open = self.advanced.contains(&key);
                let page = cx.weak_entity();
                let toggle = key.clone();
                card = card.row(
                    h_flex().w_full().px(rems(0.25)).py_1().child(
                        Button::new(SharedString::from(format!("advanced-{key}")), "Advanced")
                            .icon(if open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .on_click(move |_, _, cx| {
                                page.update(cx, |page, cx| {
                                    if !page.advanced.remove(&toggle) {
                                        page.advanced.insert(toggle.clone());
                                    }
                                    cx.notify();
                                })
                                .ok();
                            }),
                    ),
                );
                if open {
                    for item in &section.advanced {
                        card = card.row(self.field_row(&extension, item, &context, window, cx));
                    }
                }
            }
            blocks.push(("settings", card.into_any_element()));
        }
        if !detail.features.is_empty() {
            blocks.push(("features", self.features(&extension, &detail, &context, cx)));
        }
        if !pages.is_empty() {
            let rows = pages.iter().map(|label| {
                PageItem::new(format!("extension-page-{label}"), label.clone())
                    .icon(IconName::Layers)
                    .summary("Page · available in the web app")
                    .muted(!extension.enabled.value)
                    .no_chevron()
            });
            let list = PageList::new("extension-pages", "Pages").rows(rows);
            blocks.push((
                "pages",
                SettingsSection::new("extension-pages-section", "Pages")
                    .description("Pages this extension adds to the open project.")
                    .bare()
                    .row(list)
                    .into_any_element(),
            ));
        }
        for kind in &extension.account_kinds {
            if !detail
                .accounts
                .iter()
                .any(|(_, merged)| merged == &kind.kind)
            {
                let section =
                    self.accounts_section(&extension, kind, None, &accounts, &context, cx);
                blocks.push(("accounts", section));
            }
        }
        if let Some(entry) = installed {
            blocks.extend(self.installed(&entry, cx));
        }
        blocks
    }

    fn features(
        &mut self,
        extension: &Extension,
        detail: &view::Layout,
        context: &Detail,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = extension.metadata.id.clone();
        let problem = view::extension_problem(extension);
        let mut rows = Vec::new();
        for row in &detail.features {
            let (icon, summary) = (
                match row.kind {
                    view::FeatureKind::Namespace => IconName::Zap,
                    view::FeatureKind::Tool => IconName::Wrench,
                    view::FeatureKind::Skill => IconName::Library,
                },
                match &row.summary {
                    Some(summary) => format!("{} · {summary}", row.kind.label()),
                    None => row.kind.label().to_string(),
                },
            );
            let mut item = PageItem::new(
                format!("feature-{}-{}", row.kind.label(), row.id),
                row.title.clone(),
            )
            .labelled_icon(icon, format!("{} · {}", row.kind.label(), row.id))
            .summary(summary)
            .muted(!extension.enabled.value);
            if let Some(reason) = &row.problem {
                // The callout above already gives this reason.
                item = item.problem(if Some(reason) == problem.as_ref() {
                    "Unavailable".to_string()
                } else {
                    reason.clone()
                });
            }
            if let FeatureControl::Switch(field) = &row.control
                && let Some(owner) = view::lock_owner(field)
            {
                item = item.meta(
                    div()
                        .text_color(cx.theme().colors.text.muted)
                        .child(format!("Locked by {owner}")),
                );
            }
            match &row.control {
                FeatureControl::Opens(page) => {
                    let page: &'static str = page;
                    let hub_page = cx.weak_entity();
                    let title = if page == "tools" { "Tools" } else { "Skills" };
                    item = item.on_open(format!("Open {} in {title}", row.title), move |_, cx| {
                        hub_page
                            .update(cx, |_, cx| cx.emit(PageEvent::Show(page)))
                            .ok();
                    });
                }
                FeatureControl::Follows => {
                    item = item.always_on();
                }
                FeatureControl::Setting { on, .. } => {
                    let state = if *on { "On" } else { "Off" };
                    item = item.meta(
                        div()
                            .text_color(cx.theme().colors.text.muted)
                            .child(format!("{state} · set in Settings")),
                    );
                }
                FeatureControl::Switch(field) => {
                    let page = cx.weak_entity();
                    let (id, key) = (id.clone(), field.key.clone());
                    let on = field.value == Some(Value::Bool(true));
                    let disabled = context.busy || !field.editable();
                    let change = move |at: Level, next: bool, cx: &mut App| {
                        page.update(cx, |page, cx| {
                            page.change(
                                &id,
                                at,
                                Change::Setting(key.clone(), Some(next.into())),
                                cx,
                            )
                        })
                        .ok();
                    };
                    if context.layered {
                        let project_only = extension.metadata.source == "project";
                        let user_on = context
                            .user_items
                            .get(&field.key)
                            .map_or(on, |u| u.value == Some(Value::Bool(true)));
                        let mut switches = LayerSwitches::new(
                            format!("feature-{}", field.key),
                            row.title.clone(),
                            user_on,
                        )
                        .project_only(project_only)
                        .locked(context.locked)
                        .disabled(disabled)
                        .on_change(move |to, next, _, cx| change(level(to), next, cx));
                        if let Some(project) = self.project_name(cx) {
                            switches = switches.project(project, on, field.set && !context.locked);
                        }
                        item = item.meta(switches);
                    } else {
                        item = item.switch(
                            Switch::new(
                                SharedString::from(format!("feature-{}", field.key)),
                                field.field.label.clone(),
                                on,
                            )
                            .disabled(disabled)
                            .on_toggle(move |next, _, cx| change(Level::User, next, cx)),
                        );
                    }
                }
            }
            rows.push(item);
        }
        let mut section = SettingsSection::new("extension-features", "Features")
            .description(
                "The tools, Quick script namespaces and skills the agent gets when this extension \
                 is on.",
            )
            .bare();
        if context.layered
            && let Some(project) = self.project_name(cx)
        {
            section = section.above(
                h_flex().w_full().justify_end().pr(rems(0.8125)).child(
                    ColumnLabels::new(project)
                        .chevron(true)
                        .project_only(extension.metadata.source == "project")
                        .locked(context.locked),
                ),
            );
        }
        section = section.row(PageList::new("extension-features-list", "Features").rows(rows));
        if let Some(note) = view::helper_note(&detail.helpers) {
            section = section.row(
                div()
                    .pt_1()
                    .text_role(TextRole::Caption)
                    .text_color(cx.theme().colors.text.muted)
                    .child(note),
            );
        }
        section.into_any_element()
    }

    // ── Accounts ─────────────────────────────────────────────────────────

    fn request(
        &self,
        extension: &Extension,
        kind: &AccountKind,
        account: Option<Account>,
        cx: &App,
    ) -> Request {
        Request {
            state: self.state.clone(),
            kind: kind.clone(),
            account,
            project: self.project_name(cx),
            project_only: extension.metadata.source == "project",
        }
    }

    fn retry_account(&mut self, account: &Account, cx: &mut Context<Self>) {
        self.unchecked.remove(&account.id);
        let id = account.id.clone();
        let task = self
            .state
            .update(cx, |state, cx| state.test_account(&account.kind, &id, cx));
        cx.spawn(async move |this, cx| {
            if task.await.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.unchecked.insert(id);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Makes the first account of a setting the one it uses.
    fn adopt(&mut self, id: &str, key: &str, account: &Account, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let user = account.level == "user";
        let at = if user { Level::User } else { Level::Project };
        let free = state.extension_at(at, id).is_some_and(|e| {
            e.value(key).is_none()
                && e.resolved(key).is_some_and(|r| !r.source.locked)
                && !e.read_only
        });
        if free {
            self.change(
                id,
                at,
                Change::Setting(key.to_string(), Some(json!(account.id))),
                cx,
            );
        }
    }

    fn accounts_section(
        &mut self,
        extension: &Extension,
        kind: &AccountKind,
        choice: Option<&FieldItem>,
        accounts: &[Account],
        context: &Detail,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = extension.metadata.id.clone();
        let project_only = extension.metadata.source == "project";
        let accounts: Vec<&Account> = accounts.iter().filter(|a| a.kind == kind.kind).collect();
        let key = choice.map(|item| item.key.clone());
        let add = {
            let page = cx.weak_entity();
            let request = (extension.clone(), kind.clone());
            let (id, key) = (id.clone(), key.clone());
            move |part: &str| {
                let page = page.clone();
                let (extension, kind) = request.clone();
                let (id, key) = (id.clone(), key.clone());
                Button::new(
                    SharedString::from(format!("account-add-{}-{part}", kind.kind)),
                    "Add account",
                )
                .icon(IconName::Plus)
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .on_click(move |_, window, cx| {
                    let Ok(request) =
                        page.update(cx, |page, cx| page.request(&extension, &kind, None, cx))
                    else {
                        return;
                    };
                    let (page, id, key) = (page.clone(), id.clone(), key.clone());
                    AccountDialog::open(
                        request,
                        move |account, cx| {
                            let Some(key) = key.clone() else { return };
                            let (page, id, account) = (page.clone(), id.clone(), account.clone());
                            // The list is read again first.
                            cx.defer(move |cx| {
                                page.update(cx, |page, cx| page.adopt(&id, &key, &account, cx))
                                    .ok();
                            });
                        },
                        window,
                        cx,
                    );
                })
            }
        };
        let title = choice.map_or_else(|| format!("{}s", kind.label), |c| c.field.label.clone());
        let mut section = SettingsSection::new(
            SharedString::from(format!("extension-accounts-{}", kind.kind)),
            title,
        )
        .bare();
        if let Some(item) = choice {
            if let Some(description) = &item.field.description {
                section = section.description(description.clone());
            }
            if let Some(reason) = &item.read_only {
                section = section.action(
                    div()
                        .text_color(cx.theme().colors.text.muted)
                        .child(reason.clone()),
                );
            }
            if !context.layered
                && let Some(from) = context.changes.get(&item.key)
            {
                let page = cx.weak_entity();
                let (id, key) = (id.clone(), item.key.clone());
                section = section.action(ChangeIndicator::new(
                    "account-choice-reset",
                    format!("Reset to default ({from})"),
                    move |_, cx| {
                        page.update(cx, |page, cx| page.reset(&id, Level::User, &key, cx))
                            .ok();
                    },
                ));
            }
        }
        if accounts.is_empty() {
            let description = if project_only {
                "This extension is defined by the project, so its accounts stay in the project."
            } else {
                "Add one to let the extension reach the service."
            };
            return section
                .row(
                    nerve_ui::components::EmptyState::new(
                        format!("No {}s", kind.label),
                        description,
                    )
                    .card()
                    .action(add("empty")),
                )
                .into_any_element();
        }
        section = section.action(add("header"));
        if choice.is_some()
            && context.layered
            && let Some(project) = self.project_name(cx)
        {
            section = section.above(
                h_flex().w_full().justify_end().pr(rems(0.8125)).child(
                    ColumnLabels::new(project)
                        .chevron(true)
                        .project_only(project_only)
                        .locked(context.locked),
                ),
            );
        }
        let text = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_string);
        let mut rows = Vec::new();
        for account in accounts {
            let mut item = PageItem::new(format!("account-{}", account.id), account.name.clone())
                .leading(Icon::new(IconName::KeyRound))
                .summary(
                    view::account_summary(account, Some(kind)).unwrap_or_else(|| {
                        if account.level == "project" {
                            "Project account".to_string()
                        } else {
                            "Credentials stored".to_string()
                        }
                    }),
                );
            let edit = {
                let page = cx.weak_entity();
                let (extension, kind, account) = (extension.clone(), kind.clone(), account.clone());
                move |window: &mut Window, cx: &mut App| {
                    let Ok(request) = page.update(cx, |page, cx| {
                        page.request(&extension, &kind, Some(account.clone()), cx)
                    }) else {
                        return;
                    };
                    AccountDialog::open(request, |_, _| {}, window, cx);
                }
            };
            item = item.on_open(format!("Edit {}", account.name), edit.clone());
            let unchecked = self.unchecked.contains(&account.id);
            let problem = if unchecked {
                Some("Couldn’t test the connection".to_string())
            } else {
                match account.state.as_str() {
                    "ready" => None,
                    "needs_sign_in" => Some("Needs sign-in".to_string()),
                    _ => Some(
                        account
                            .error
                            .clone()
                            .unwrap_or_else(|| "Credential does not work".to_string()),
                    ),
                }
            };
            if let Some(problem) = problem {
                item = item.problem(problem);
                if unchecked || account.state == "failed" {
                    let page = cx.weak_entity();
                    let account = account.clone();
                    item = item.problem_action("Retry", move |_, cx| {
                        page.update(cx, |page, cx| page.retry_account(&account, cx))
                            .ok();
                    });
                } else if account.state == "needs_sign_in" && kind.signs_in() {
                    let page = cx.weak_entity();
                    let (extension, kind, account) =
                        (extension.clone(), kind.clone(), account.clone());
                    item = item.problem_action("Sign in", move |window, cx| {
                        let Ok(request) = page.update(cx, |page, cx| {
                            page.request(&extension, &kind, Some(account.clone()), cx)
                        }) else {
                            return;
                        };
                        AccountDialog::open_sign_in(request, window, cx);
                    });
                } else {
                    item = item.problem_action("Edit", edit);
                }
            }
            if let (Some(field), Some(key)) = (choice, &key) {
                let radio = |at: Level, checked: bool, disabled: bool, label: String| {
                    let page = cx.weak_entity();
                    let (id, key, account) = (id.clone(), key.clone(), account.id.clone());
                    ButtonLike::new(
                        SharedString::from(format!("use-{}-{account}", at.key())),
                        label,
                    )
                    .role(Role::RadioButton)
                    .toggled(checked)
                    .size(ControlSize::Small)
                    .disabled(disabled)
                    .on_click(move |_, _, cx| {
                        let change = Change::Setting(key.clone(), Some(json!(account)));
                        page.update(cx, |page, cx| page.change(&id, at, change, cx))
                            .ok();
                    })
                    .child(Radio::new(checked))
                };
                let disabled = context.busy || !field.editable();
                if context.layered {
                    let user_item = context.user_items.get(key);
                    let user_value = text(context.inherited.as_ref().and_then(|e| e.value(key)));
                    let value = if context.locked {
                        user_value.clone()
                    } else {
                        text(field.value.as_ref())
                    };
                    let user = (account.level != "project" && !project_only).then(|| {
                        radio(
                            Level::User,
                            user_value.as_deref() == Some(&account.id),
                            context.busy
                                || context.locked
                                || !user_item.is_none_or(FieldItem::editable),
                            format!("Use {} at User level", account.name),
                        )
                    });
                    let cell = |child: Option<ButtonLike>| {
                        h_flex().w_24().flex_none().justify_center().children(child)
                    };
                    item = item.meta(h_flex().child(cell(user)).child(cell(Some(radio(
                        Level::Project,
                        value.as_deref() == Some(&account.id),
                        disabled || context.locked,
                        format!("Use {} in this project", account.name),
                    )))));
                } else {
                    item = item.action(radio(
                        Level::User,
                        text(field.value.as_ref()).as_deref() == Some(&account.id),
                        disabled,
                        format!("Use {}", account.name),
                    ));
                }
            }
            rows.push(item);
        }
        section
            .row(
                PageList::new(
                    SharedString::from(format!("accounts-{}", kind.kind)),
                    format!("{}s", kind.label),
                )
                .rows(rows),
            )
            .into_any_element()
    }

    // ── Installed ────────────────────────────────────────────────────────

    fn installed(&mut self, entry: &CatalogEntry, cx: &mut Context<Self>) -> Blocks {
        let mut blocks: Blocks = Vec::new();
        for (index, diagnostic) in entry.diagnostics.iter().enumerate() {
            let tone = if diagnostic.level == "error" {
                Tone::Destructive
            } else {
                Tone::Warning
            };
            blocks.push((
                "",
                Callout::new(
                    ("extension-diagnostic", index),
                    tone,
                    diagnostic.message.clone(),
                )
                .into_any_element(),
            ));
        }
        if !entry.adds.is_empty() {
            let rows = entry.adds.iter().enumerate().map(|(index, item)| {
                let icon = if item.broad {
                    IconName::TriangleAlert
                } else {
                    match item.kind.as_str() {
                        "network" => IconName::Globe,
                        "account" => IconName::KeyRound,
                        "tools" => IconName::Wrench,
                        "ui" => IconName::Layers,
                        "code" => IconName::Blocks,
                        _ => IconName::Zap,
                    }
                };
                PageItem::new(format!("extension-adds-{index}"), item.text.clone())
                    .icon(icon)
                    .compact()
                    .no_chevron()
            });
            blocks.push((
                "adds",
                SettingsSection::new("extension-adds", "Adds")
                    .description("What this extension adds to Nerve and what it can reach.")
                    .bare()
                    .row(
                        PageList::new("extension-adds-list", "What this extension adds").rows(rows),
                    )
                    .into_any_element(),
            ));
        }
        let consent = view::consent_state(entry);
        let target = self.review_target(entry, cx);
        // Revoke declines exactly the version its review read.
        let trusted = match (&target, consent.can_revoke) {
            (Some(target), true) => {
                let key = serde_json::to_string(target).unwrap_or_default();
                if self.trusted.as_ref().is_none_or(|(k, ..)| *k != key) {
                    let (hub, api) = (self.hub.clone(), self.documents.read(cx).api());
                    let target = target.clone();
                    let review = cx.new(|cx| ItemReview::new(hub, api, target, cx));
                    let observe = cx.observe(&review, |_, _, cx| cx.notify());
                    self.trusted = Some((key, review, observe));
                }
                self.trusted.as_ref().map(|(_, review, _)| review.clone())
            }
            _ => None,
        };
        let muted = cx.theme().colors.text.muted;
        let mut source = SettingsSection::new("extension-source", "Source").divided();
        for (label, value, mono) in view::source_rows(entry) {
            let value = div()
                .min_w_0()
                .text_color(muted)
                .when(mono, |el| el.font_mono().text_role(TextRole::Caption))
                .child(value);
            source = source.row(FieldRow::new(RowText::new(label)).control(value));
        }
        let mut actions = h_flex().justify_end().gap_2().child(consent.label);
        if consent.can_review
            && let Some(review) = self.review(entry, cx)
        {
            actions = actions.child(
                Button::new("extension-review", "Review")
                    .size(ControlSize::Small)
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, window, cx| review(window, cx)),
            );
        }
        if let Some(review) = trusted {
            let item = review.read(cx);
            let busy = item.busy() || item.detail().is_none();
            actions = actions.child(
                Button::new("extension-revoke", "Revoke")
                    .size(ControlSize::Small)
                    .style(ButtonStyle::Outlined)
                    .disabled(busy)
                    .on_click(move |_, _, cx| review.update(cx, |review, cx| review.decline(cx))),
            );
        }
        source = source.row(
            FieldRow::new(RowText::new("Trust").description(consent.description)).control(actions),
        );
        blocks.push(("source", source.into_any_element()));
        blocks
    }
}

/// What the rows of one detail share.
struct Detail {
    layered: bool,
    locked: bool,
    busy: bool,
    narrow: bool,
    changes: BTreeMap<String, String>,
    choices: AccountChoices,
    user_items: HashMap<String, FieldItem>,
    inherited: Option<Extension>,
}

impl SettingsPage for ExtensionsPage {
    fn header(
        &mut self,
        item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let state = self.state.read(cx);
        let Some(id) = item else {
            let reload = self.state.clone();
            return PageHeader {
                actions: vec![
                    Button::new("extensions-reload", "Reload")
                        .icon(IconName::RotateCcw)
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .disabled(state.saving())
                        .on_click(move |_, _, cx| {
                            reload.update(cx, |state, cx| state.reload_installed(cx))
                        })
                        .into_any_element(),
                ],
                ..PageHeader::default()
            };
        };
        let Some(extension) = state.view().and_then(|v| v.extension(id)) else {
            return PageHeader {
                title: Some(id.to_string().into()),
                ..PageHeader::default()
            };
        };
        let source = extension.enabled.source.clone();
        let mut actions = Vec::new();
        if source.locked {
            let by = source.profile.as_deref().unwrap_or("profile");
            actions.push(
                div()
                    .text_color(cx.theme().colors.text.muted)
                    .child(format!("Locked by {by}"))
                    .into_any_element(),
            );
        }
        if state.project_id().is_none() {
            let page = cx.weak_entity();
            let id = id.to_string();
            actions.push(
                Switch::new(
                    "extension-enabled",
                    format!("Enable {}", extension.metadata.name),
                    extension.enabled.value,
                )
                .hide_label()
                .disabled(state.saving() || extension.read_only || source.locked)
                .on_toggle(move |on, _, cx| {
                    page.update(cx, |page, cx| {
                        page.change(&id, Level::User, Change::Enabled(Some(on)), cx)
                    })
                    .ok();
                })
                .into_any_element(),
            );
        }
        PageHeader {
            title: Some(extension.metadata.name.clone().into()),
            description: Some(extension.metadata.description.clone().into()),
            actions,
        }
    }

    fn title_mark(&self, item: Option<&str>, _cx: &App) -> Option<AnyElement> {
        item.map(|_| mark(false).into_any_element())
    }

    fn blocks(
        &mut self,
        item: Option<&str>,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        match item {
            Some(id) => self.detail(id, layout, window, cx),
            None => {
                // Leaving an extension drops its fields, saving what was typed.
                self.inputs.clear();
                self.list(cx)
            }
        }
    }

    fn ready(&self, cx: &App) -> bool {
        self.state.read(cx).view().is_some()
    }
}
