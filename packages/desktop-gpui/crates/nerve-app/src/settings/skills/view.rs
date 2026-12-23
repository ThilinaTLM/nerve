use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement,
    IntoElement, ParentElement, SharedString, Styled, Subscription, Window, div, rems,
};
use nerve_client::contracts::{ConfigurationReviewTarget, TrustState};
use nerve_ui::components::{
    Callout, EmptyState, PageItem, PageList, SearchField, SettingsSection, TipBadge,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::catalog::{
    self, Orphan, Row, SEARCH_MIN, Sides, Skill, Source, orphans, parse_item, pointer,
};
use crate::hub::HubEvent;
use crate::review::format::kind_line;
use crate::settings::api::Method;
use crate::settings::documents::{AgentDocument, AgentDocuments};
use crate::settings::item_review::{ItemReview, ItemReviewEvent};
use crate::settings::layered::{Layer, apply_layer_change};
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::ui::{
    AgentNotices, LayerSwitches, Origin, OriginGroup, agent_notices, item_review_callout,
    item_review_sections,
};
use crate::trust::TrustStateBadge;

/// Browser CLIs whose skills Nerve reads, with where to install them.
const BROWSER_CLIS: [(Source, &str, &str, &str); 2] = [
    (
        Source::AgentBrowser,
        "Agent Browser",
        "a separate, automated browser",
        "https://github.com/vercel-labs/agent-browser#installation",
    ),
    (
        Source::BrowserValet,
        "Browser Valet",
        "your own Chrome, with your logins",
        "https://github.com/ThilinaTLM/browser-valet#quick-start",
    ),
];

struct Review {
    item: String,
    review: Entity<ItemReview>,
    _subscriptions: [Subscription; 2],
}

pub struct SkillsPage {
    documents: Entity<AgentDocuments>,
    /// `None` until `skill.list` answered.
    skills: Option<Vec<Skill>>,
    error: Option<String>,
    /// Bumped per read; late answers are dropped.
    generation: u64,
    search: Entity<TextArea>,
    review: Option<Review>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for SkillsPage {}

impl SkillsPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let hub = documents.read(cx).hub().clone();
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Search skills")
        });
        let subscriptions = vec![
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
                HubEvent::Connected => this.load(cx),
                HubEvent::WorkbenchNotice { event_type, .. }
                    if event_type == "configuration.decided" =>
                {
                    this.load(cx)
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            documents,
            skills: None,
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
        let params = match documents.project_id() {
            Some(id) => json!({ "projectId": id }),
            None => json!({}),
        };
        let reply = documents.api().call(Method::SkillList, params);
        cx.spawn(async move |this, cx| {
            let result = reply.await.and_then(|value| {
                serde_json::from_value::<Vec<Skill>>(value["skills"].clone())
                    .map_err(|e| e.to_string())
            });
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(skills) => {
                        this.skills = Some(skills);
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The documents' problem, else the catalog's.
    fn problem(&self, cx: &App) -> Option<String> {
        let documents = self.documents.read(cx);
        documents
            .error(Layer::User)
            .or_else(|| documents.error(Layer::Project))
            .map(str::to_string)
            .or_else(|| self.error.clone())
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.documents.update(cx, |documents, cx| {
            documents.load(Layer::User, cx).detach();
            documents.load(Layer::Project, cx).detach();
        });
        self.load(cx);
    }

    fn write(&mut self, layer: Layer, kind: &str, name: &str, choice: Option<bool>, cx: &mut App) {
        let (changes, resets) = match choice {
            Some(on) => (json!({ "skills": { kind: { name: on } } }), Vec::new()),
            None => (json!({}), vec![pointer(kind, name)]),
        };
        self.documents.update(cx, |documents, cx| {
            documents.save(layer, changes, resets, cx).detach()
        });
    }

    fn clear(&mut self, unused: &[Orphan], cx: &mut Context<Self>) {
        for layer in [Layer::User, Layer::Project] {
            let resets: Vec<String> = unused
                .iter()
                .filter(|o| o.layer == layer)
                .map(|o| pointer(o.kind, &o.name))
                .collect();
            if !resets.is_empty() {
                self.documents.update(cx, |documents, cx| {
                    documents.save(layer, json!({}), resets, cx).detach()
                });
            }
        }
    }

    fn target(&self, layer: Layer, name: &str, cx: &App) -> Option<ConfigurationReviewTarget> {
        let mut target = json!({ "kind": "skill", "scope": "user", "id": name });
        if layer == Layer::Project {
            target["scope"] = "project".into();
            target["projectId"] = self.documents.read(cx).project_id()?.into();
        }
        serde_json::from_value(target).ok()
    }

    /// Opens the review dialog on the skill.
    fn open_review(&mut self, layer: Layer, name: &str, cx: &mut Context<Self>) {
        let Some(target) = self.target(layer, name, cx) else {
            return;
        };
        let hub = self.documents.read(cx).hub().clone();
        hub.update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
    }

    fn row(
        &self,
        row: &Row,
        project: Option<&SharedString>,
        locked: bool,
        saving: bool,
        cx: &mut Context<Self>,
    ) -> PageItem {
        let skill = row.skill;
        let id = SharedString::from(format!("skill-{}", skill.file_path));
        let name = SharedString::from(skill.name.clone());
        let page = cx.weak_entity();
        let (value, kind, skill_name) = (row.value.clone(), skill.source.kind(), name.clone());
        let mut switches = LayerSwitches::new(id.clone(), name.clone(), row.user)
            .project_only(skill.source == Source::Project)
            .pending(skill.pending())
            .inapplicable(row.replaced)
            .locked(locked)
            .user_locked(self.documents.read(cx).user_locked())
            .disabled(saving)
            .on_change(move |layer, next, _, cx| {
                let _ = page.update(cx, |this, cx| {
                    apply_layer_change(&value, layer, Some(next), |layer, choice| {
                        this.write(layer, kind, &skill_name, choice, cx)
                    });
                });
            });
        if let Some(project) = project {
            switches = switches.project(project.clone(), row.project, row.project_set);
        }
        let description = !skill.description.is_empty();
        let mut item = PageItem::new(id.clone(), name.clone())
            .summary(if description {
                skill.description.clone()
            } else {
                skill.file_path.clone()
            })
            .mono(!description)
            .meta(switches);
        if let Some(problem) = skill.approval_problem() {
            let page = cx.weak_entity();
            let layer = if skill.source == Source::Project {
                Layer::Project
            } else {
                Layer::User
            };
            let name = name.clone();
            item = item
                .problem(problem)
                .problem_action("Review", move |_, cx| {
                    let _ = page.update(cx, |this, cx| this.open_review(layer, &name, cx));
                });
        }
        if skill.trust_state == Some(TrustState::Declined) {
            item = item.badge(
                TrustStateBadge::new(
                    SharedString::from(format!("{id}-declined")),
                    TrustState::Declined,
                )
                .changed(skill.changed_since_decision),
            );
        }
        if row.replaced {
            item = item.badge(TipBadge::new(
                SharedString::from(format!("{id}-replaced")),
                "Replaced in project",
                format!(
                    "The project has its own {}; this one is not used there.",
                    skill.name
                ),
            ));
        }
        if skill.reviewable() {
            let (page, target) = (cx.weak_entity(), skill.item());
            item = item.on_open(format!("Review {}", skill.name), move |_, cx| {
                let target = target.clone();
                let _ = page.update(cx, |_, cx| cx.emit(PageEvent::Open(target)));
            });
        }
        item
    }

    fn missing_clis(&self, skills: &[Skill], cx: &App) -> Option<AnyElement> {
        let missing: Vec<_> = BROWSER_CLIS
            .iter()
            .filter(|(source, ..)| !skills.iter().any(|s| s.source == *source))
            .collect();
        if missing.is_empty() {
            return None;
        }
        let muted = cx.theme().colors.text.muted;
        let links =
            v_flex()
                .mt_1()
                .gap_0p5()
                .children(missing.iter().map(|(_, name, detail, url)| {
                    h_flex()
                        .flex_wrap()
                        .child(
                            Button::new(*url, *name)
                                .size(ControlSize::Small)
                                .on_click(move |_, _, cx| cx.open_url(url)),
                        )
                        .child(div().text_color(muted).child(format!(": {detail}")))
                }));
        Some(
            Callout::new("skills-clis", Tone::Info, "Add browser skills")
                .icon(IconName::Info)
                .text(
                    "Install a browser CLI on this computer, then restart Nerve to list its \
                     skills here.",
                )
                .below(links)
                .into_any_element(),
        )
    }

    fn unused(&self, unused: Vec<Orphan>, cx: &mut Context<Self>) -> AnyElement {
        let rows = unused.iter().map(|orphan| {
            let id = SharedString::from(format!(
                "unused-{}-{}-{}",
                orphan.layer as u8, orphan.kind, orphan.name
            ));
            let page = cx.weak_entity();
            let one = [orphan.clone()];
            PageItem::new(id.clone(), orphan.name.clone())
                .icon(match orphan.kind {
                    "agentBrowser" => IconName::SkillAgentBrowser,
                    "browserValet" => IconName::SkillBrowserValet,
                    _ => IconName::FolderOpen,
                })
                .summary(format!(
                    "Saved {} as {}; no skill with this name is installed.",
                    if orphan.layer == Layer::User {
                        "for you"
                    } else {
                        "in this project"
                    },
                    if orphan.enabled {
                        "enabled"
                    } else {
                        "disabled"
                    },
                ))
                .action(
                    IconButton::new(
                        SharedString::from(format!("{id}-remove")),
                        IconName::Trash2,
                        "Remove entry",
                    )
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |this, cx| this.clear(&one, cx));
                    }),
                )
        });
        let list = PageList::new("skills-unused", "Unused skill entries").rows(rows);
        let page = cx.weak_entity();
        SettingsSection::new("unused-entries", "Unused entries")
            .info(
                "Saved on/off decisions for skill names that are not installed. They do nothing \
                 today, but would apply to any future skill taking that name.",
            )
            .action(
                Button::new("skills-remove-unused", "Remove all")
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |this, cx| this.clear(&unused, cx));
                    }),
            )
            .bare()
            .row(list)
            .into_any_element()
    }

    fn list(&mut self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let mut blocks: Vec<(&'static str, AnyElement)> =
            agent_notices(&self.documents, AgentNotices::Page, cx)
                .into_iter()
                .map(|notice| ("", notice))
                .collect();
        let error = self.problem(cx);
        if let Some(error) = &error {
            let page = cx.weak_entity();
            blocks.push((
                "",
                Callout::new("skills-error", Tone::Destructive, error.clone())
                    .action(
                        Button::new("skills-retry", "Retry")
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .on_click(move |_, _, cx| {
                                let _ = page.update(cx, |this, cx| this.retry(cx));
                            }),
                    )
                    .into_any_element(),
            ));
        }
        let documents = self.documents.read(cx);
        let project = documents.project_name(cx);
        let locked = documents.locked();
        let saving = documents.saving(Layer::User) || documents.saving(Layer::Project);
        let sides = |layer| match documents.document(layer) {
            Some(AgentDocument::Available {
                overrides,
                inherited,
                ..
            }) => Some((overrides.clone(), inherited.clone())),
            _ => None,
        };
        let user = sides(Layer::User);
        let own = project.as_ref().and_then(|_| sides(Layer::Project));
        let (Some(skills), Some(user)) = (&self.skills, user) else {
            if error.is_none() {
                blocks.push(("", loading()));
            }
            return blocks;
        };
        if project.is_some() && own.is_none() {
            if error.is_none() {
                blocks.push(("", loading()));
            }
            return blocks;
        }
        let none = Value::Null;
        let side = |pair: &(Value, Value)| -> (Value, Value) { pair.clone() };
        let user = side(&user);
        let user = Sides {
            overrides: &user.0,
            inherited: &user.1,
        };
        // A locked column shows User's values and is never written.
        let own_sides = own.as_ref().map(|(overrides, inherited)| Sides {
            overrides: if locked { &none } else { overrides },
            inherited,
        });
        let layered = project.is_some();
        let rows = catalog::rows(skills, user, own_sides, layered);
        blocks.extend(self.missing_clis(skills, cx).map(|callout| ("", callout)));
        let mut query = String::new();
        if rows.len() >= SEARCH_MIN {
            query = self.search.read(cx).text().to_string();
            blocks.push((
                "",
                div()
                    .w(rems(20.))
                    .max_w_full()
                    .child(SearchField::new(&self.search))
                    .into_any_element(),
            ));
        }
        for source in Source::ALL {
            let group: Vec<PageItem> = rows
                .iter()
                .filter(|r| r.skill.source == source && r.skill.matches(&query))
                .map(|row| self.row(row, project.as_ref(), locked, saving, cx))
                .collect();
            if group.is_empty() {
                continue;
            }
            let origin = match source {
                Source::Project => Origin::Project,
                Source::User => Origin::User,
                Source::AgentBrowser => Origin::AgentBrowser,
                Source::BrowserValet => Origin::BrowserValet,
                Source::Nerve => Origin::Builtin,
            };
            let mut element = OriginGroup::new(origin, project.clone())
                .locked(locked)
                .rows(group);
            if source == Source::Nerve {
                element = element.icon(IconName::SkillNerve);
            }
            blocks.push(("", element.into_any_element()));
        }
        if rows.is_empty() && error.is_none() {
            let this_project = if layered { "this project, " } else { "" };
            blocks.push((
                "",
                div()
                    .text_color(cx.theme().colors.text.muted)
                    .child(format!(
                        "Skills come from your skills directory, {this_project}Nerve, and the \
                         agent-browser and bvl CLIs."
                    ))
                    .into_any_element(),
            ));
        }
        let mut layers = vec![(Layer::User, user)];
        if let Some(own) = own_sides {
            layers.push((Layer::Project, own));
        }
        let unused = orphans(&rows, &layers);
        if !unused.is_empty() {
            blocks.push(("unused-entries", self.unused(unused, cx)));
        }
        blocks
    }

    /// Keeps the review of the open item.
    fn sync_review(&mut self, item: Option<&str>, cx: &mut Context<Self>) {
        if self.review.as_ref().map(|r| r.item.as_str()) == item {
            return;
        }
        self.review = None;
        let Some(item) = item else { return };
        let Some((layer, name)) = parse_item(item) else {
            return;
        };
        let Some(target) = self.target(layer, name, cx) else {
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
            item: item.to_string(),
            review,
            _subscriptions: subscriptions,
        });
    }

    fn unavailable(&self, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let error = self
            .review
            .as_ref()
            .and_then(|r| r.review.read(cx).error().map(str::to_string));
        let description = error.unwrap_or_else(|| {
            format!(
                "There is no skill named \"{name}\" here any more. It may have been renamed, \
                 moved or deleted."
            )
        });
        let (retry, back) = (cx.weak_entity(), cx.weak_entity());
        let actions = h_flex()
            .gap_2()
            .child(
                Button::new("skill-retry", "Retry")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = retry.update(cx, |this, cx| {
                            if let Some(review) = &this.review {
                                review.review.update(cx, |r, cx| r.load(cx));
                            }
                        });
                    }),
            )
            .child(
                Button::new("skill-back", "Back to Skills")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = back.update(cx, |_, cx| cx.emit(PageEvent::Back));
                    }),
            );
        EmptyState::new("Skill not available", description)
            .card()
            .action(actions)
            .into_any_element()
    }

    fn detail(
        &mut self,
        item: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let name = parse_item(item).map_or(item, |(_, name)| name);
        let Some(review) = self.review.as_ref().map(|r| r.review.clone()) else {
            return vec![("", self.unavailable(name, cx))];
        };
        let state = review.read(cx);
        if state.detail().is_none() {
            let body = if state.loading() {
                loading()
            } else {
                self.unavailable(name, cx)
            };
            return vec![("", body)];
        }
        let mut blocks: Vec<(&'static str, AnyElement)> =
            item_review_callout(&review, "the agent is not told about it", cx)
                .map(|callout| ("", callout))
                .into_iter()
                .collect();
        blocks.extend(item_review_sections(&review, window, cx));
        blocks
    }
}

fn loading() -> AnyElement {
    div()
        .id("skills-loading")
        .child(EmptyState::new("Loading…", ""))
        .into_any_element()
}

impl SettingsPage for SkillsPage {
    fn header(
        &mut self,
        item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        self.sync_review(item, cx);
        let Some(item) = item else {
            return PageHeader::default();
        };
        let (layer, name) = parse_item(item).unwrap_or((Layer::User, item));
        let detail = self
            .review
            .as_ref()
            .and_then(|r| r.review.read(cx).detail());
        let description = match detail {
            Some(detail) => kind_line(detail),
            None if layer == Layer::Project => "Skill · Project".into(),
            None => "Skill · User".into(),
        };
        PageHeader {
            title: Some(name.to_string().into()),
            description: Some(description.into()),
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
        self.skills.is_some()
    }
}
