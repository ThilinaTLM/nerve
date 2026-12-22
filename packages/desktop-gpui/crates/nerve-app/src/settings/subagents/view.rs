use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement,
    IntoElement, ParentElement, SharedString, Styled, Subscription, Window, div, rems,
};
use nerve_client::contracts::{ConfigurationReviewTarget, ModelInfo, TrustState};
use nerve_ui::components::{
    Callout, EmptyState, PageItem, PageList, SearchField, SettingsSection, TipBadge,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::catalog::{self, Change, Entry, Names, Origin, Row, changes, summary, value_text};
use crate::hub::HubEvent;
use crate::settings::api::Method;
use crate::settings::documents::AgentDocuments;
use crate::settings::general;
use crate::settings::item_review::{ItemReview, ItemReviewEvent};
use crate::settings::layered::{Layer, Layered, apply_layer_change};
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::state::lead_profiles;
use crate::settings::ui::{
    AgentNotices, LayerSwitches, Origin as Group, OriginGroup, agent_notices, item_review_callout,
    item_review_sections, layer_enabled_table,
};
use crate::trust::TrustStateBadge;
use crate::views::model_picker::model_name;

/// Search appears on lists at least this long (`SETTINGS_SEARCH_MIN`).
const SEARCH_MIN: usize = 20;
const NOT_PORTED: &str = "Editing isn't available in the native app yet.";

struct Review {
    item: String,
    review: Entity<ItemReview>,
    _subscriptions: [Subscription; 2],
}

#[derive(Default)]
struct Listing {
    profiles: Vec<Entry>,
    diagnostics: Vec<catalog::Diagnostic>,
}

/// The launch switches of one profile.
struct Launch {
    value: Layered<bool>,
    user: bool,
    project: bool,
    set: bool,
}

pub struct SubagentsPage {
    documents: Entity<AgentDocuments>,
    /// `None` until both listings answered.
    listings: Option<(Listing, Option<Listing>)>,
    models: Vec<ModelInfo>,
    /// (id, name) of the permission rule sets.
    rule_sets: Vec<(String, String)>,
    lead_profiles: Vec<(String, String)>,
    error: Option<String>,
    /// Bumped per read; late answers are dropped.
    generation: u64,
    search: Entity<TextArea>,
    review: Option<Review>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for SubagentsPage {}

impl SubagentsPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let hub = documents.read(cx).hub().clone();
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Search profiles")
        });
        let subscriptions = vec![
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
                HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx),
                HubEvent::WorkbenchNotice { event_type, .. }
                    if event_type.starts_with("agentProfiles.")
                        || event_type == "configuration.decided" =>
                {
                    this.load(cx)
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            documents,
            listings: None,
            models: Vec::new(),
            rule_sets: Vec::new(),
            lead_profiles: Vec::new(),
            error: None,
            generation: 0,
            search,
            review: None,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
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
        let models = api.call(Method::ModelList, json!({}));
        let rule_sets = api.call(Method::RuleSetList, json!({}));
        cx.spawn(async move |this, cx| {
            let user = user.await;
            let project = match project {
                Some(reply) => Some(reply.await),
                None => None,
            };
            let (models, rule_sets) = (models.await, rule_sets.await);
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                let user = user.map(|value| {
                    this.lead_profiles = lead_profiles(&value["profiles"]);
                    listing(&value)
                });
                let project = project.map(|r| r.map(|value| listing(&value))).transpose();
                match user.and_then(|user| Ok((user, project?))) {
                    Ok(listings) => {
                        this.listings = Some(listings);
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                if let Ok(value) = models {
                    this.models =
                        serde_json::from_value(value["models"].clone()).unwrap_or_default();
                }
                if let Ok(value) = rule_sets {
                    this.rule_sets = value["ruleSets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|r| {
                            Some((r["id"].as_str()?.into(), r["name"].as_str()?.into()))
                        })
                        .collect();
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn rows(&self) -> Vec<Row> {
        self.listings
            .as_ref()
            .map(|(user, project)| {
                catalog::rows(
                    &user.profiles,
                    project.as_ref().map(|p| p.profiles.as_slice()),
                )
            })
            .unwrap_or_default()
    }

    fn row_of(&self, item: &str) -> Option<Row> {
        self.rows().into_iter().find(|row| row.id() == item)
    }

    fn with_names<T>(&self, f: impl FnOnce(&Names) -> T) -> T {
        let model = |provider: &str, id: &str| {
            self.models
                .iter()
                .find(|m| m.provider == provider && m.model_id == id)
                .map_or_else(|| id.to_string(), model_name)
        };
        let named = |list: &[(String, String)], key: &str| {
            list.iter()
                .find(|(id, _)| id == key)
                .map_or_else(|| key.to_string(), |(_, name)| name.clone())
        };
        let permission = |id: &str| named(&self.rule_sets, id);
        let profile = |id: &str| named(&self.lead_profiles, id);
        f(&Names {
            model: &model,
            permission: &permission,
            profile: &profile,
        })
    }

    /// A layer's file as written; `None` while it is not read, and for a
    /// locked project.
    fn choices(&self, layer: Layer, cx: &App) -> Option<Value> {
        let documents = self.documents.read(cx);
        if layer == Layer::Project && documents.locked() {
            return None;
        }
        Some(general::normalize(
            documents.overrides(layer)?,
            documents.inherited(layer)?,
        ))
    }

    fn launch(&self, row: &Row, cx: &App) -> Launch {
        let builtin = row.enabled_by_default();
        let choice = |layer| {
            self.choices(layer, cx)
                .and_then(|c| c["subagents"][row.entry.name.as_str()]["enabled"].as_bool())
        };
        let (user, project) = (choice(Layer::User), choice(Layer::Project));
        let at_user = user.unwrap_or(builtin);
        Launch {
            value: Layered {
                builtin_default: builtin,
                user,
                project,
            },
            user: at_user,
            project: project.unwrap_or(at_user),
            set: project.is_some(),
        }
    }

    fn switches(&self, row: &Row, cx: &mut Context<Self>) -> LayerSwitches {
        let launch = self.launch(row, cx);
        let documents = self.documents.read(cx);
        let project = documents.project_name(cx);
        let locked = documents.locked();
        let saving = documents.saving(Layer::User) || documents.saving(Layer::Project);
        let (page, name, value) = (cx.weak_entity(), row.entry.name.clone(), launch.value);
        let mut switches = LayerSwitches::new(
            SharedString::from(format!("launch-{}", row.id())),
            format!("{} launches", row.label()),
            launch.user,
        )
        .project_only(row.origin == Origin::Project)
        .pending(row.problem().is_some() || row.declined())
        .inapplicable(row.replaced)
        .locked(locked)
        .disabled(saving)
        .on_change(move |layer, next, _, cx| {
            let _ = page.update(cx, |this, cx| {
                apply_layer_change(&value, layer, Some(next), |layer, choice| {
                    this.write_launch(layer, &name, choice, cx)
                });
            });
        });
        if let Some(project) = project {
            switches = switches.project(project, launch.project, launch.set);
        }
        switches
    }

    fn write_launch(&mut self, layer: Layer, name: &str, choice: Option<bool>, cx: &mut App) {
        let (changes, resets) = match choice {
            Some(on) => (
                json!({ "subagents": { name: { "enabled": on } } }),
                Vec::new(),
            ),
            None => (json!({}), vec![pointer(name, "enabled")]),
        };
        self.documents.update(cx, |documents, cx| {
            documents.save(layer, changes, resets, cx).detach()
        });
    }

    fn target(&self, row: &Row, cx: &App) -> Option<ConfigurationReviewTarget> {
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

    /// Opens the review dialog on the profile; a broken file opens its page.
    fn open_review(&mut self, row: &Row, cx: &mut Context<Self>) {
        let target = self.target(row, cx).filter(|_| row.waiting());
        match target {
            Some(target) => {
                let hub = self.documents.read(cx).hub().clone();
                hub.update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
            }
            None => cx.emit(PageEvent::Open(row.id())),
        }
    }

    fn item(&self, row: &Row, cx: &mut Context<Self>) -> PageItem {
        let id = SharedString::from(format!("profile-{}", row.id()));
        let label = row.label().to_string();
        let mut item = PageItem::new(id.clone(), label.clone())
            .icon(IconName::Users)
            .muted(row.replaced);
        if let Some(definition) = row.definition() {
            item = item.summary(self.with_names(|names| summary(&changes(definition), names)));
        }
        if let Some(problem) = row.problem() {
            let (page, row) = (cx.weak_entity(), row.clone());
            item = item
                .problem(problem)
                .problem_action("Review", move |_, cx| {
                    let _ = page.update(cx, |this, cx| this.open_review(&row, cx));
                });
        }
        if row.declined() {
            item = item.badge(TrustStateBadge::new(
                SharedString::from(format!("{id}-declined")),
                TrustState::Declined,
            ));
        }
        let badge = |part: &str, text: &'static str, tip: &'static str| {
            TipBadge::new(SharedString::from(format!("{id}-{part}")), text, tip)
        };
        if row.definition().is_some_and(|d| d["usableBy"] == "both") {
            item = item.badge(badge(
                "both",
                "Both",
                "Usable as the main agent and as a sub-agent.",
            ));
        }
        if let Some(lower) = &row.entry.shadows {
            let text = if lower == "builtin" {
                "Replaces built-in"
            } else {
                "Replaces your copy"
            };
            item = item.badge(badge(
                "replaces",
                text,
                "Same ID as a profile from a lower level, so this copy is used instead.",
            ));
        }
        if row.replaced {
            item = item.badge(badge(
                "replaced",
                "Replaced by the project copy",
                "The project has a profile with the same ID, which is used instead of this one \
                 there.",
            ));
        }
        if row.launchable() {
            item = item.meta(self.switches(row, cx));
        }
        let (page, target) = (cx.weak_entity(), row.id());
        item.on_open(format!("Open {label}"), move |_, cx| {
            let target = target.clone();
            let _ = page.update(cx, |_, cx| cx.emit(PageEvent::Open(target)));
        })
    }

    fn error_callout(&self, error: String, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.weak_entity();
        Callout::new("profiles-error", Tone::Destructive, error)
            .action(
                Button::new("profiles-reload", "Reload")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |this, cx| {
                            this.documents.update(cx, |documents, cx| {
                                documents.load(Layer::User, cx).detach();
                                documents.load(Layer::Project, cx).detach();
                            });
                            this.load(cx);
                        });
                    }),
            )
            .into_any_element()
    }

    fn list(&mut self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let mut blocks: Vec<(&'static str, AnyElement)> =
            agent_notices(&self.documents, AgentNotices::Page, cx)
                .into_iter()
                .map(|notice| ("", notice))
                .collect();
        let error = self.error.clone().or_else(|| {
            let documents = self.documents.read(cx);
            documents
                .error(Layer::User)
                .or_else(|| documents.error(Layer::Project))
                .map(str::to_string)
        });
        if let Some(error) = error {
            blocks.push(("", self.error_callout(error, cx)));
        }
        let Some((user, project)) = &self.listings else {
            if self.error.is_none() {
                blocks.push(("", loading()));
            }
            return blocks;
        };
        let diagnostics = user
            .diagnostics
            .iter()
            .chain(project.iter().flat_map(|p| &p.diagnostics));
        for (ix, d) in diagnostics.enumerate() {
            let text = format!("{}: {}{}", d.code, d.path, d.pointer);
            let callout = Callout::new(("profiles-diagnostic", ix), Tone::Warning, text);
            blocks.push(("", callout.into_any_element()));
        }
        let rows = self.rows();
        let mut query = String::new();
        if rows.len() >= SEARCH_MIN {
            query = self.search.read(cx).text().to_lowercase();
            blocks.push((
                "",
                div()
                    .w(rems(20.))
                    .max_w_full()
                    .child(SearchField::new(&self.search))
                    .into_any_element(),
            ));
        }
        let documents = self.documents.read(cx);
        let project = documents.project_name(cx);
        let locked = documents.locked();
        for origin in [Origin::Project, Origin::User, Origin::Builtin] {
            if origin == Origin::Project && project.is_none() {
                continue;
            }
            let items: Vec<PageItem> = rows
                .iter()
                .filter(|row| row.origin == origin)
                .filter(|row| {
                    let when = row
                        .definition()
                        .and_then(|d| d["whenToUse"].as_str())
                        .unwrap_or("");
                    let text = format!("{} {} {when}", row.label(), row.entry.name).to_lowercase();
                    query.split_whitespace().all(|term| text.contains(term))
                })
                .map(|row| self.item(row, cx))
                .collect();
            let group = match origin {
                Origin::Project => Group::Project,
                Origin::User => Group::User,
                Origin::Builtin => Group::Builtin,
            };
            let mut element = OriginGroup::new(group, project.clone())
                .locked(locked)
                .rows(items);
            if origin != Origin::Builtin && query.trim().is_empty() {
                element = element.empty("No profiles here yet", NOT_PORTED, None);
            }
            blocks.push(("", element.into_any_element()));
        }
        blocks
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
            cx.subscribe(&review, |this, _, _: &ItemReviewEvent, cx| this.load(cx)),
        ];
        self.review = Some(Review {
            item: row.id(),
            review,
            _subscriptions: subscriptions,
        });
    }

    /// Launch settings from before profiles had a model outrank it.
    fn launch_model_warnings(&self, row: &Row, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let name = row.entry.name.clone();
        let mut out = Vec::new();
        for (layer, place) in [(Layer::User, ""), (Layer::Project, " in this project")] {
            let Some(own) = self.choices(layer, cx) else {
                continue;
            };
            let own = &own["subagents"][name.as_str()];
            let model = own["model"]["modelId"].as_str();
            let reasoning = own["reasoningLevel"].as_str();
            if own["model"].is_null() && reasoning.is_none() {
                continue;
            }
            let reasoning = reasoning.map(|r| format!(" · {r}")).unwrap_or_default();
            let text = format!(
                "Launches use {}{reasoning} from an earlier launch setting{place}, which \
                 outranks this profile's model.",
                model.unwrap_or("the profile model")
            );
            let (page, name) = (cx.weak_entity(), name.clone());
            let clear = Button::new(("profile-model-clear", layer as usize), "Use profile model")
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .disabled(self.documents.read(cx).saving(layer))
                .on_click(move |_, _, cx| {
                    let resets = vec![pointer(&name, "model"), pointer(&name, "reasoningLevel")];
                    let _ = page.update(cx, |this, cx| {
                        this.documents.update(cx, |documents, cx| {
                            documents.save(layer, json!({}), resets, cx).detach()
                        })
                    });
                });
            out.push(
                Callout::new(("profile-model", layer as usize), Tone::Warning, text)
                    .action(clear)
                    .into_any_element(),
            );
        }
        out
    }

    fn detail(
        &mut self,
        item: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        if self.listings.is_none() {
            return vec![("", loading())];
        }
        let Some(row) = self.row_of(item) else {
            return vec![("", self.not_found(item, cx))];
        };
        let mut blocks: Vec<(&'static str, AnyElement)> =
            agent_notices(&self.documents, AgentNotices::Page, cx)
                .into_iter()
                .map(|notice| ("", notice))
                .collect();
        let documents = self.documents.read(cx);
        let project = documents.project_name(cx);
        let locked = documents.locked();
        if let Some(error) = documents
            .error(Layer::User)
            .or_else(|| documents.error(Layer::Project))
            .map(str::to_string)
        {
            blocks.push(("", self.error_callout(error, cx)));
        }
        let review = self.review.as_ref().map(|r| r.review.clone());
        match &review {
            Some(review) if row.untrusted() => blocks.extend(
                item_review_callout(review, "Nerve doesn't offer or use it", cx)
                    .map(|callout| ("", callout)),
            ),
            _ if row.replaced => {
                let place = if project.is_some() {
                    " in this project"
                } else {
                    ""
                };
                let text =
                    format!("Replaced by the project copy. Changes here have no effect{place}.");
                let (page, copy) = (cx.weak_entity(), format!("project:{}", row.entry.name));
                let open = Button::new("profile-open-copy", "Open the copy")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let copy = copy.clone();
                        let _ = page.update(cx, |_, cx| cx.emit(PageEvent::Open(copy)));
                    });
                let callout = Callout::new("profile-replaced", Tone::Neutral, text).action(open);
                blocks.push(("", callout.into_any_element()));
            }
            _ => {}
        }
        blocks.push((
            "",
            Callout::new("profile-read-only", Tone::Neutral, NOT_PORTED)
                .icon(IconName::Info)
                .into_any_element(),
        ));
        for (ix, d) in row
            .entry
            .diagnostics
            .iter()
            .filter(|d| d.code != "needs-review" && d.code != "declined")
            .enumerate()
        {
            let text = format!("{}: {}", d.code, d.pointer);
            let page = cx.weak_entity();
            let reload = Button::new(("profile-diagnostic-reload", ix), "Reload")
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .on_click(move |_, _, cx| {
                    let _ = page.update(cx, |this, cx| this.load(cx));
                });
            let callout =
                Callout::new(("profile-diagnostic", ix), Tone::Warning, text).action(reload);
            blocks.push(("", callout.into_any_element()));
        }
        blocks.extend(
            self.launch_model_warnings(&row, cx)
                .into_iter()
                .map(|warning| ("", warning)),
        );
        if let Some(definition) = row.definition() {
            if row.launchable() {
                let switches = self.switches(&row, cx);
                blocks.push((
                    "",
                    layer_enabled_table(
                        "The main agent can launch it.",
                        project,
                        row.origin == Origin::Project,
                        locked,
                        switches,
                    ),
                ));
            }
            blocks.push(("profile", profile_section(&row, definition, cx)));
            blocks.push(("changes", self.changes_section(&changes(definition))));
        }
        if let Some(review) = review.filter(|_| row.untrusted()) {
            blocks.extend(item_review_sections(&review, window, cx));
        }
        blocks
    }

    fn not_found(&self, item: &str, cx: &mut Context<Self>) -> AnyElement {
        let (back, reload) = (cx.weak_entity(), cx.weak_entity());
        let actions = h_flex()
            .gap_2()
            .child(
                Button::new("profile-back", "Back to profiles")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = back.update(cx, |_, cx| cx.emit(PageEvent::Back));
                    }),
            )
            .child(
                Button::new("profile-reload", "Reload")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = reload.update(cx, |this, cx| this.load(cx));
                    }),
            );
        EmptyState::new(
            "Profile not found",
            format!("No profile is registered as “{item}”."),
        )
        .card()
        .action(actions)
        .into_any_element()
    }

    /// What the profile changes, read-only.
    fn changes_section(&self, changes: &[Change]) -> AnyElement {
        let section = SettingsSection::new("profile-changes", "Changes")
            .description("Starts from your settings; change only what this profile needs.")
            .info(
                "Recommended changes apply when the profile starts and can be changed in the \
                 conversation. Required ones are locked.",
            )
            .bare();
        if changes.is_empty() {
            return section
                .row(EmptyState::new("Uses your defaults", "").card())
                .into_any_element();
        }
        let groups = [("Basics", ""), ("Tools", "tool:"), ("Skills", "skill:")];
        let body = groups.iter().filter_map(|&(title, prefix)| {
            let rows: Vec<PageItem> = changes
                .iter()
                .filter(|c| match prefix {
                    "" => !c.key.starts_with("tool:") && !c.key.starts_with("skill:"),
                    prefix => c.key.starts_with(prefix),
                })
                .map(|change| {
                    let id = SharedString::from(format!("change-{}", change.key));
                    let value = self.with_names(|names| value_text(change, names));
                    let mut item = PageItem::new(id.clone(), change.label.clone())
                        .summary(if value.is_empty() {
                            "Not written yet".to_string()
                        } else {
                            value
                        })
                        .no_chevron();
                    if let Some(required) = change.required {
                        let (text, tone, tip) = if required {
                            (
                                "Required",
                                Tone::Info,
                                "Locked: conversations using this profile can't change it.",
                            )
                        } else {
                            (
                                "Recommended",
                                Tone::Success,
                                "Applied when the profile starts; the conversation can still \
                                 change it.",
                            )
                        };
                        let badge =
                            TipBadge::new(SharedString::from(format!("{id}-mode")), text, tip);
                        item = item.badge(badge.tone(tone));
                    }
                    item
                })
                .collect();
            (!rows.is_empty()).then(|| {
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .child(div().pl_1().child(GroupLabel::new(title).flush()))
                    .child(PageList::new(title, title).rows(rows))
            })
        });
        section
            .row(v_flex().w_full().gap_3().children(body))
            .into_any_element()
    }
}

fn pointer(name: &str, field: &str) -> String {
    let name = name.replace('~', "~0").replace('/', "~1");
    format!("/overrides/subagents/{name}/{field}")
}

fn listing(value: &Value) -> Listing {
    Listing {
        profiles: serde_json::from_value(value["profiles"].clone())
            .inspect_err(|e| log::warn!("agentProfiles.list: {e}"))
            .unwrap_or_default(),
        diagnostics: serde_json::from_value(value["diagnostics"].clone()).unwrap_or_default(),
    }
}

/// Label, ID, when to use and used as, read-only.
fn profile_section(row: &Row, definition: &Value, cx: &App) -> AnyElement {
    let muted = cx.theme().colors.text.muted;
    let used_as = match definition["usableBy"].as_str() {
        Some("lead") => "Main agent",
        Some("both") => "Both",
        _ => "Sub-agent",
    };
    let field = move |label: &'static str, value: String| {
        h_flex()
            .id(label)
            .w_full()
            .px_3()
            .py_2()
            .gap_3()
            .items_start()
            .child(div().w(rems(8.)).flex_none().child(label))
            .child(div().flex_1().min_w_0().text_color(muted).child(value))
            .into_any_element()
    };
    let when = definition["whenToUse"].as_str().unwrap_or("").to_string();
    SettingsSection::new("profile-head", "Profile")
        .divided()
        .rows([
            field("Label", row.label().to_string()),
            field("ID", row.entry.name.clone()),
            field("When to use", when),
            field("Used as", used_as.to_string()),
        ])
        .into_any_element()
}

fn loading() -> AnyElement {
    EmptyState::new("Loading…", "").into_any_element()
}

impl SettingsPage for SubagentsPage {
    fn header(
        &mut self,
        item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        self.sync_review(item, cx);
        let Some(row) = item.and_then(|item| self.row_of(item)) else {
            return PageHeader {
                title: item.map(|i| i.to_string().into()),
                ..Default::default()
            };
        };
        let mut actions = Vec::new();
        let documents = self.documents.read(cx);
        if row.origin != Origin::Builtin && !row.entry.path.is_empty() {
            let hub = documents.hub().clone();
            let project = documents.project_id().map(str::to_string);
            let path = row.entry.path.clone();
            if let Some(project) = project {
                actions.push(
                    Button::new("profile-open-file", "Open file")
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            hub.update(cx, |hub, cx| {
                                if hub.selected_project(cx) != Some(project.as_str()) {
                                    hub.select_project(project.clone(), cx);
                                }
                                hub.open_file(&path, None, cx);
                            });
                        })
                        .into_any_element(),
                );
            }
        }
        if let Some(review) = self.review.as_ref().filter(|_| !row.untrusted()) {
            let review = review.review.clone();
            actions.push(
                Button::new("profile-review", "Review")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| review.update(cx, |r, cx| r.trust(cx)))
                    .into_any_element(),
            );
        }
        PageHeader {
            title: Some(row.label().to_string().into()),
            description: Some(
                row.definition()
                    .and_then(|d| d["whenToUse"].as_str())
                    .unwrap_or("")
                    .to_string()
                    .into(),
            ),
            actions,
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
