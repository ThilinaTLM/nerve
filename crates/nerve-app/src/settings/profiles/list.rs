//! The profiles by origin (the web's `ProfilesList`): for sub-agents with
//! their launch switches.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, rems,
};
use nerve_client::contracts::TrustState;
use nerve_ui::components::{PageItem, SearchField, TipBadge};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::catalog::{Kind, Origin, Row};
use super::changes::changes;
use super::page::{ProfilesPage, loading};
use super::summary::summary;
use crate::settings::general;
use crate::settings::layered::{Layer, Layered, apply_layer_change};
use crate::settings::page::PageEvent;
use crate::settings::ui::{
    AgentNotices, LayerSwitches, Origin as Group, OriginGroup, agent_notices,
};
use crate::trust::TrustStateBadge;

/// Search appears on lists at least this long (`SETTINGS_SEARCH_MIN`).
const SEARCH_MIN: usize = 20;

/// The launch switches of one profile.
struct Launch {
    value: Layered<bool>,
    user: bool,
    project: bool,
    set: bool,
}

pub(in crate::settings) fn pointer(name: &str, field: &str) -> String {
    let name = name.replace('~', "~0").replace('/', "~1");
    format!("/overrides/subagents/{name}/{field}")
}

impl ProfilesPage {
    /// A layer's file as written; `None` while it is not read, and for a
    /// locked project.
    pub(super) fn choices(&self, layer: Layer, cx: &App) -> Option<Value> {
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

    pub(super) fn switches(&self, row: &Row, cx: &mut Context<Self>) -> LayerSwitches {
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
        .user_locked(documents.user_locked())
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

    /// Opens the review dialog on the profile; a broken file opens its page.
    fn open_review(&mut self, item: &str, cx: &mut Context<Self>) {
        let target = self
            .row_of(item)
            .filter(|row| row.waiting())
            .and_then(|row| self.target(&row, cx));
        match target {
            Some(target) => {
                let hub = self.documents.read(cx).hub().clone();
                hub.update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
            }
            None => cx.emit(PageEvent::Open(item.to_string())),
        }
    }

    fn item(&self, row: &Row, cx: &mut Context<Self>) -> PageItem {
        let id = SharedString::from(format!("profile-{}", row.id()));
        let label = row.label().to_string();
        let icon = match self.kind {
            Kind::Lead => IconName::Bot,
            Kind::Subagent => IconName::Users,
        };
        let mut item = PageItem::new(id.clone(), label.clone())
            .icon(icon)
            .muted(row.replaced);
        if let Some(definition) = row.definition() {
            item = item.summary(self.with_names(|names| summary(&changes(definition), names)));
        }
        if let Some(problem) = row.problem() {
            let (page, target) = (cx.weak_entity(), row.id());
            item = item
                .problem(problem)
                .problem_action("Review", move |_, cx| {
                    let _ = page.update(cx, |this, cx| this.open_review(&target, cx));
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
        if row.definition().is_some() {
            let (page, target) = (cx.weak_entity(), row.id());
            item = item.meta(
                IconButton::new(
                    SharedString::from(format!("{id}-duplicate")),
                    IconName::Copy,
                    format!("Duplicate {}", row.entry.name),
                )
                .size(ControlSize::Small)
                .disabled(self.busy)
                .on_click(move |_, window, cx| {
                    let _ = page.update(cx, |this, cx| this.duplicate(&target, window, cx));
                }),
            );
        }
        if self.kind == Kind::Subagent && row.launchable() {
            item = item.meta(self.switches(row, cx));
        }
        let (page, target) = (cx.weak_entity(), row.id());
        item.on_open(format!("Open {label}"), move |_, cx| {
            let target = target.clone();
            let _ = page.update(cx, |_, cx| cx.emit(PageEvent::Open(target)));
        })
    }

    pub(super) fn list(&mut self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let mut blocks: Vec<(&'static str, AnyElement)> =
            agent_notices(&self.documents, AgentNotices::Page, cx)
                .into_iter()
                .map(|notice| ("", notice))
                .collect();
        blocks.extend(self.notices(cx));
        if self.listings.is_none() {
            if self.error.is_none() {
                blocks.push(("", loading()));
            }
            return blocks;
        }
        let rows = self.rows(Some(self.kind));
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
                .layers(self.kind == Kind::Subagent)
                .locked(locked)
                .rows(items);
            if origin != Origin::Builtin && query.trim().is_empty() {
                let layer = if origin == Origin::Project {
                    Layer::Project
                } else {
                    Layer::User
                };
                let page = cx.weak_entity();
                let new = Button::new(
                    SharedString::from(format!("profile-new-{}", origin.key())),
                    "New profile",
                )
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .on_click(move |_, window: &mut Window, cx| {
                    let _ = page.update(cx, |this, cx| this.new_profile(layer, window, cx));
                });
                element = element.empty(
                    "No profiles here yet",
                    "Duplicate a profile, or start a new one.",
                    Some(new.into_any_element()),
                );
            }
            blocks.push(("", element.into_any_element()));
        }
        blocks
    }
}
