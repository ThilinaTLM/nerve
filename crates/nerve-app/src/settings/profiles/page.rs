//! The profile files a page lists and edits (the web's `ProfilesStore`): the
//! user listing (user and built-in profiles), the tab's project listing, and
//! the two layers' launch settings. Every write goes to the file's own layer,
//! checked against the digest on screen.

use std::collections::HashMap;

use futures::future::{FutureExt as _, LocalBoxFuture};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, IntoElement,
    SharedString, Subscription, Task, Window,
};
use nerve_client::contracts::{ConfigurationReviewTarget, ModelInfo};
use nerve_ui::components::{Callout, EmptyState};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::catalog::{self, Diagnostic, Entry, Kind, Origin, Row};
use super::changes::{self, Draft};
use super::summary::Names;
use crate::hub::HubEvent;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::documents::AgentDocuments;
use crate::settings::item_review::{ItemReview, ItemReviewEvent};
use crate::settings::layered::Layer;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::ui::LevelMenu;
use crate::views::model_picker::model_name;

pub(super) const NOT_WRITTEN: &str = "Not written yet";

#[derive(Default)]
pub(super) struct Listing {
    pub profiles: Vec<Entry>,
    pub diagnostics: Vec<Diagnostic>,
}

pub(super) struct Review {
    pub item: String,
    pub review: Entity<ItemReview>,
    _subscriptions: [Subscription; 2],
}

/// The Label and When to use fields of the open profile.
pub(super) struct Head {
    pub item: String,
    /// What the file held when the fields were last filled.
    shown: (String, String),
}

pub struct ProfilesPage {
    pub(super) kind: Kind,
    pub(super) documents: Entity<AgentDocuments>,
    /// `None` until both listings answered.
    pub(super) listings: Option<(Listing, Option<Listing>)>,
    pub(super) models: Vec<ModelInfo>,
    pub(super) providers: Option<std::collections::HashSet<String>>,
    /// The raw `permissionRuleSet.list` entries.
    pub(super) rule_sets: Vec<Value>,
    /// The raw `skill.list` entries.
    pub(super) skills: Vec<Value>,
    pub(super) error: Option<String>,
    /// One profile write at a time.
    pub(super) busy: bool,
    /// A profile's last failed write, by row id.
    pub(super) errors: HashMap<String, String>,
    /// Bumped per read; late answers are dropped.
    generation: u64,
    pub(super) search: Entity<TextArea>,
    pub(super) review: Option<Review>,
    pub(super) head: Option<Head>,
    pub(super) label: Entity<TextArea>,
    pub(super) when: Entity<TextArea>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for ProfilesPage {}

/// A write's result, or why it was refused.
pub(super) type Job = LocalBoxFuture<'static, Result<(), String>>;

fn saved(result: Result<Value, String>) -> Result<(), String> {
    let value = result?;
    match value["status"].as_str().unwrap_or("refused") {
        "saved" => Ok(()),
        status => Err(format!("{status}: reload and review before saving again.")),
    }
}

/// The definition on disk, when it is still the one on screen.
async fn snapshot(
    api: &dyn SettingsApi,
    scope: &Value,
    name: &str,
    digest: &str,
) -> Result<(Value, String), String> {
    let read = api
        .call(
            Method::ProfilesRead,
            json!({ "scope": scope, "name": name }),
        )
        .await?;
    let status = read["status"].as_str().unwrap_or("refused");
    if status != "available" {
        return Err(format!("Profile {status}; reload before editing."));
    }
    let definition = &read["profile"]["definition"];
    if read["profile"]["digest"] != digest || definition.is_null() {
        return Err("Profile changed; reload before editing.".to_string());
    }
    let local = read["localDigest"]
        .as_str()
        .unwrap_or("missing")
        .to_string();
    Ok((definition.clone(), local))
}

impl ProfilesPage {
    pub fn new(kind: Kind, ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let hub = documents.read(cx).hub().clone();
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Search profiles")
        });
        let label = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .accessible_name("Label")
                .tab_stop()
        });
        let when = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("Use when…")
                .accessible_name("When to use")
                .tab_stop()
        });
        // The two fields save when they lose focus, the label also on Enter.
        let label_focus = label.focus_handle(cx);
        let when_focus = when.focus_handle(cx);
        let subscriptions = vec![
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.observe(&label, |_, _, cx| cx.notify()),
            cx.observe(&when, |_, _, cx| cx.notify()),
            cx.on_blur(&label_focus, window, |this, _, cx| this.save_head(cx)),
            cx.on_blur(&when_focus, window, |this, _, cx| this.save_head(cx)),
            cx.subscribe(&label, |this, _, event: &TextAreaEvent, cx| {
                if matches!(event, TextAreaEvent::Submit) {
                    this.save_head(cx)
                }
            }),
            cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
                HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx).detach(),
                HubEvent::WorkbenchNotice { event_type, .. }
                    if [
                        "agentProfiles.",
                        "providers.",
                        "auth.",
                        "secrets.",
                        "skills.",
                    ]
                    .iter()
                    .any(|p| event_type.starts_with(p))
                        || event_type == "configuration.decided" =>
                {
                    this.load(cx).detach()
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            kind,
            documents,
            listings: None,
            models: Vec::new(),
            providers: None,
            rule_sets: Vec::new(),
            skills: Vec::new(),
            error: None,
            busy: false,
            errors: HashMap::new(),
            generation: 0,
            search,
            review: None,
            head: None,
            label,
            when,
            _subscriptions: subscriptions,
        };
        this.load(cx).detach();
        this
    }

    /// Reads the listings and what the editors offer again.
    pub(super) fn load(&mut self, cx: &mut Context<Self>) -> Task<()> {
        self.generation += 1;
        let generation = self.generation;
        let documents = self.documents.read(cx);
        let api = documents.api();
        let user = api.call(
            Method::ProfilesList,
            json!({ "scope": { "scope": "user" } }),
        );
        let project = documents
            .scope(Layer::Project)
            .map(|scope| api.call(Method::ProfilesList, json!({ "scope": scope })));
        let skills = match documents.project_id() {
            Some(id) => json!({ "projectId": id }),
            None => json!({}),
        };
        let skills = api.call(Method::SkillList, skills);
        let models = api.call(Method::ModelList, json!({}));
        let providers = api.call(Method::ProvidersList, json!({}));
        let rule_sets = api.call(Method::RuleSetList, json!({}));
        cx.spawn(async move |this, cx| {
            let user = user.await;
            let project = match project {
                Some(reply) => Some(reply.await),
                None => None,
            };
            let (skills, models) = (skills.await, models.await);
            let (providers, rule_sets) = (providers.await, rule_sets.await);
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                let project = project.map(|r| r.map(|v| listing(&v))).transpose();
                match user.and_then(|user| Ok((listing(&user), project?))) {
                    Ok(listings) => {
                        this.listings = Some(listings);
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                let entries = |result: Result<Value, String>, key: &str| {
                    result.ok().and_then(|value| value[key].as_array().cloned())
                };
                if let Some(skills) = entries(skills, "skills") {
                    this.skills = skills;
                }
                if let Ok(value) = models {
                    this.models =
                        serde_json::from_value(value["models"].clone()).unwrap_or_default();
                }
                if let Some(providers) = entries(providers, "providers") {
                    this.providers = Some(
                        providers
                            .iter()
                            .filter(|p| p["configured"] == true)
                            .filter_map(|p| p["provider"].as_str().map(str::to_string))
                            .collect(),
                    );
                }
                if let Some(rule_sets) = entries(rule_sets, "ruleSets") {
                    this.rule_sets = rule_sets;
                }
                cx.notify();
            });
        })
    }

    pub(super) fn rows(&self, kind: Option<Kind>) -> Vec<Row> {
        self.listings
            .as_ref()
            .map(|(user, project)| {
                catalog::rows(
                    &user.profiles,
                    project.as_ref().map(|p| p.profiles.as_slice()),
                    kind,
                )
            })
            .unwrap_or_default()
    }

    pub(super) fn row_of(&self, item: &str) -> Option<Row> {
        self.rows(None).into_iter().find(|row| row.id() == item)
    }

    /// Every ID in use, whichever origin it comes from.
    pub(super) fn taken(&self) -> Vec<String> {
        self.rows(None).into_iter().map(|r| r.entry.name).collect()
    }

    /// (name, label) of the profiles a main agent can use.
    pub(super) fn lead_profiles(&self) -> Vec<(String, String)> {
        self.rows(Some(Kind::Lead))
            .iter()
            .filter(|r| r.definition().is_some())
            .map(|r| (r.entry.name.clone(), r.label().to_string()))
            .collect()
    }

    pub(super) fn with_names<T>(&self, f: impl FnOnce(&Names) -> T) -> T {
        let model = |provider: &str, id: &str| {
            self.models
                .iter()
                .find(|m| m.provider == provider && m.model_id == id)
                .map_or_else(|| id.to_string(), model_name)
        };
        let permission = |id: &str| {
            self.rule_sets
                .iter()
                .find(|r| r["id"] == id)
                .and_then(|r| r["name"].as_str())
                .unwrap_or(id)
                .to_string()
        };
        let profile = |name: &str| {
            self.rows(None)
                .iter()
                .find(|r| r.entry.name == name)
                .map_or_else(|| name.to_string(), |r| r.label().to_string())
        };
        f(&Names {
            model: &model,
            permission: &permission,
            profile: &profile,
        })
    }

    /// The scope a row's file is written in; `None` for built-in profiles.
    fn scope_of(&self, origin: Origin, cx: &App) -> Option<Value> {
        match origin {
            Origin::User => Some(json!({ "scope": "user" })),
            Origin::Project => self.documents.read(cx).scope(Layer::Project),
            Origin::Builtin => None,
        }
    }

    pub(super) fn scope_of_layer(&self, layer: Layer, cx: &App) -> Option<Value> {
        self.documents.read(cx).scope(layer)
    }

    /// Runs one write and reads the listings again. Its error is kept for the
    /// profile's page and returned to the caller.
    fn mutate(
        &mut self,
        item: String,
        job: Job,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        if self.busy {
            return Task::ready(Err("Another change is being saved.".to_string()));
        }
        self.busy = true;
        self.errors.remove(&item);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = job.await;
            if let Ok(reload) = this.update(cx, |this, cx| this.load(cx)) {
                reload.await;
            }
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                if let Err(e) = &result {
                    this.errors.insert(item, e.clone());
                }
                cx.notify();
            });
            result
        })
    }

    /// Saves a definition as a new file of `layer`.
    pub(super) fn create_file(
        &mut self,
        layer: Layer,
        definition: Value,
        cx: &mut Context<Self>,
    ) -> Task<Result<String, String>> {
        let Some(scope) = self.scope_of_layer(layer, cx) else {
            return Task::ready(Err("Open a project first.".to_string()));
        };
        let origin = match layer {
            Layer::User => Origin::User,
            Layer::Project => Origin::Project,
        };
        let name = definition["name"].as_str().unwrap_or("").to_string();
        let item = catalog::row_id(origin, &name);
        let api = self.documents.read(cx).api();
        let params = json!({
            "scope": scope,
            "name": name,
            "expectedDigest": "missing",
            "definition": definition,
        });
        let job = async move { saved(api.call(Method::ProfilesSave, params).await) };
        let write = self.mutate(item.clone(), job.boxed_local(), cx);
        cx.spawn(async move |this, cx| {
            let result = write.await;
            // The dialog shows the problem; there is no page to keep it on.
            let _ = this.update(cx, |this, _| this.errors.remove(&item));
            result.map(|()| item)
        })
    }

    /// Writes the file a row has, with `edit` applied to what it holds.
    pub(super) fn edit_file(
        &mut self,
        row: &Row,
        edit: impl FnOnce(Value) -> Result<Value, String> + 'static,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(scope) = self.scope_of(row.origin, cx) else {
            return Task::ready(Err("Built-in profiles are read-only.".to_string()));
        };
        let api = self.documents.read(cx).api();
        let (name, digest) = (row.entry.name.clone(), row.entry.digest.clone());
        let job = async move {
            let (definition, local) = snapshot(&*api, &scope, &name, &digest).await?;
            let params = json!({
                "scope": scope,
                "name": name,
                "expectedDigest": local,
                "definition": edit(definition)?,
            });
            saved(api.call(Method::ProfilesSave, params).await)
        };
        self.mutate(row.id(), job.boxed_local(), cx)
    }

    pub(super) fn persist_change(
        &mut self,
        row: &Row,
        change: Draft,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        self.edit_file(row, move |d| changes::apply(&d, &change), cx)
    }

    /// Deletes the file; a copy that replaced a lower profile reveals it.
    pub(super) fn remove(&mut self, item: &str, cx: &mut Context<Self>) {
        let Some(row) = self.row_of(item) else {
            return;
        };
        let Some(scope) = self.scope_of(row.origin, cx) else {
            return;
        };
        let api = self.documents.read(cx).api();
        let (name, digest) = (row.entry.name.clone(), row.entry.digest.clone());
        let job = async move {
            let (_, local) = snapshot(&*api, &scope, &name, &digest).await?;
            let params = json!({ "scope": scope, "name": name, "expectedDigest": local });
            saved(api.call(Method::ProfilesReset, params).await)
        };
        let write = self.mutate(row.id(), job.boxed_local(), cx);
        cx.spawn(async move |this, cx| {
            if write.await.is_ok() {
                let _ = this.update(cx, |_, cx| cx.emit(PageEvent::Back));
            }
        })
        .detach();
    }

    /// Re-reads files from disk (all of the user's and project's without
    /// `item`), then the listings.
    pub(super) fn reload_files(&mut self, item: Option<String>, cx: &mut Context<Self>) {
        let api = self.documents.read(cx).api();
        let targets: Vec<(String, Value)> = self
            .rows(None)
            .into_iter()
            .filter(|row| item.as_ref().is_none_or(|item| *item == row.id()))
            .filter_map(|row| {
                let scope = self.scope_of(row.origin, cx)?;
                let target =
                    json!({ "document": "profile", "scope": scope, "name": row.entry.name });
                Some((row.id(), json!({ "target": target })))
            })
            .collect();
        cx.spawn(async move |this, cx| {
            let mut failed = None;
            for (id, params) in targets {
                if let Err(e) = api.call(Method::AgentReload, params).await {
                    failed = Some(e);
                }
                let _ = this.update(cx, |this, _| this.errors.remove(&id));
            }
            if let Ok(reload) = this.update(cx, |this, cx| {
                this.documents.update(cx, |documents, cx| {
                    documents.load(Layer::User, cx).detach();
                    documents.load(Layer::Project, cx).detach();
                });
                this.load(cx)
            }) {
                reload.await;
            }
            if let Some(e) = failed {
                let _ = this.update(cx, |this, cx| {
                    this.error = Some(e);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Saves the Label and When to use fields when they differ from the file.
    pub(super) fn save_head(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.head.as_ref().and_then(|h| self.row_of(&h.item)) else {
            return;
        };
        let Some(definition) = row.definition() else {
            return;
        };
        let label = self.label.read(cx).text().trim().to_string();
        let when = self.when.read(cx).text().trim().to_string();
        let label_changed = label != definition["label"].as_str().unwrap_or("");
        let when_changed =
            !when.is_empty() && when != definition["whenToUse"].as_str().unwrap_or("");
        if !label_changed && !when_changed {
            return;
        }
        self.edit_file(
            &row,
            move |mut next| {
                if let Some(map) = next.as_object_mut() {
                    if label_changed && label.is_empty() {
                        map.remove("label");
                    } else if label_changed {
                        map.insert("label".into(), label.into());
                    }
                    if when_changed {
                        map.insert("whenToUse".into(), when.into());
                    }
                }
                Ok(next)
            },
            cx,
        )
        .detach();
    }

    /// Fills the two fields when the open profile or its file changed.
    fn sync_head(&mut self, item: Option<&str>, cx: &mut Context<Self>) {
        let Some(row) = item.and_then(|item| self.row_of(item)) else {
            self.head = None;
            return;
        };
        let text = |key: &str| {
            row.definition()
                .and_then(|d| d[key].as_str())
                .unwrap_or("")
                .to_string()
        };
        let shown = (text("label"), text("whenToUse"));
        let id = row.id();
        let read_only = row.origin == Origin::Builtin;
        for input in [&self.label, &self.when] {
            input.update(cx, |input, cx| input.set_disabled(read_only, cx));
        }
        if self
            .head
            .as_ref()
            .is_some_and(|h| h.item == id && h.shown == shown)
        {
            return;
        }
        self.label
            .update(cx, |input, cx| input.set_text(shown.0.clone(), cx));
        self.when
            .update(cx, |input, cx| input.set_text(shown.1.clone(), cx));
        self.head = Some(Head { item: id, shown });
    }

    pub(super) fn target(&self, row: &Row, cx: &App) -> Option<ConfigurationReviewTarget> {
        if row.origin == Origin::Builtin {
            return None;
        }
        let mut target = json!({ "kind": "agent-profile", "scope": "user", "id": row.entry.name });
        if row.origin == Origin::Project {
            target["scope"] = "project".into();
            target["projectId"] = self.documents.read(cx).project_id()?.into();
        }
        serde_json::from_value(target).ok()
    }

    /// Keeps the review of the open profile, when it can have one.
    fn sync_review(&mut self, item: Option<&str>, cx: &mut Context<Self>) {
        if self.review.as_ref().map(|r| r.item.as_str()) == item {
            return;
        }
        self.review = None;
        let Some(row) = item.and_then(|item| self.row_of(item)) else {
            return;
        };
        let Some(target) = self.target(&row, cx) else {
            return;
        };
        let documents = self.documents.read(cx);
        let (hub, api) = (documents.hub().clone(), documents.api());
        let review = cx.new(|cx| ItemReview::new(hub, api, target, cx));
        let subscriptions = [
            cx.observe(&review, |_, _, cx| cx.notify()),
            cx.subscribe(&review, |this, _, _: &ItemReviewEvent, cx| {
                this.load(cx).detach()
            }),
        ];
        self.review = Some(Review {
            item: row.id(),
            review,
            _subscriptions: subscriptions,
        });
    }

    pub(super) fn error_callout(&self, error: String, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.weak_entity();
        Callout::new("profiles-error", Tone::Destructive, error)
            .action(
                Button::new("profiles-reload", "Reload")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |this, cx| this.reload_files(None, cx));
                    }),
            )
            .into_any_element()
    }

    /// The listing's and the settings files' problems.
    pub(super) fn notices(&self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = Vec::new();
        let documents = self.documents.read(cx);
        let error = self.error.clone().or_else(|| {
            documents
                .error(Layer::User)
                .or_else(|| documents.error(Layer::Project))
                .map(str::to_string)
        });
        if let Some(error) = error {
            blocks.push(("", self.error_callout(error, cx)));
        }
        if let Some((user, project)) = &self.listings {
            let diagnostics = user
                .diagnostics
                .iter()
                .chain(project.iter().flat_map(|p| &p.diagnostics));
            for (ix, d) in diagnostics.enumerate() {
                let text = format!("{}: {}{}", d.code, d.path, d.pointer);
                let callout = Callout::new(("profiles-diagnostic", ix), Tone::Warning, text);
                blocks.push(("", callout.into_any_element()));
            }
        }
        blocks
    }
}

fn listing(value: &Value) -> Listing {
    Listing {
        profiles: serde_json::from_value(value["profiles"].clone())
            .inspect_err(|e| tracing::warn!("agentProfiles.list: {e}"))
            .unwrap_or_default(),
        diagnostics: serde_json::from_value(value["diagnostics"].clone()).unwrap_or_default(),
    }
}

pub(super) fn loading() -> AnyElement {
    EmptyState::new("Loading…", "").into_any_element()
}

impl SettingsPage for ProfilesPage {
    fn header(
        &mut self,
        item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        self.sync_review(item, cx);
        self.sync_head(item, cx);
        let Some(item) = item else {
            let page = cx.weak_entity();
            let new = LevelMenu::new("profile-new", "New profile")
                .icon(IconName::Plus)
                .project(self.documents.read(cx).project_name(cx).is_some())
                .on_select(move |layer, window, cx| {
                    let _ = page.update(cx, |this, cx| this.new_profile(layer, window, cx));
                });
            return PageHeader {
                actions: vec![new.into_any_element()],
                ..Default::default()
            };
        };
        let Some(row) = self.row_of(item) else {
            return PageHeader {
                title: Some(SharedString::from(item.to_string())),
                ..Default::default()
            };
        };
        PageHeader {
            title: Some(row.label().to_string().into()),
            description: Some(
                row.definition()
                    .and_then(|d| d["whenToUse"].as_str())
                    .unwrap_or("")
                    .to_string()
                    .into(),
            ),
            actions: Vec::new(),
        }
    }

    fn blocks(
        &mut self,
        item: Option<&str>,
        _layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        match item {
            Some(item) => self.detail(item, window, cx),
            None => self.list(cx),
        }
    }

    fn ready(&self, _cx: &App) -> bool {
        self.listings.is_some()
    }
}
