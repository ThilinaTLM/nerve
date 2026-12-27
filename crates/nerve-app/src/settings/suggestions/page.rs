//! The list of suggestions and one suggestion's page.

use std::rc::Rc;

use futures::future::FutureExt as _;
use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, IntoElement,
    ParentElement as _, SharedString, Styled as _, Subscription, Task, Window, div, rems,
};
use nerve_client::contracts::ConfigurationReviewTarget;
use nerve_ui::components::{
    Badge, Button, ButtonStyle, Callout, EmptyState, IconButton, PageItem, SearchField,
    SettingsSection, TipBadge,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::model::{ProjectFile, Source, Status, of_source};
use crate::hub::HubEvent;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::documents::AgentDocuments;
use crate::settings::item_review::{ItemReview, ItemReviewEvent};
use crate::settings::layered::Layer;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::ui::{
    LayerSwitches, LevelMenu, Origin, OriginGroup, file_review_callout, item_review_callout,
    item_review_sections, layer_enabled_table,
};
use crate::trust::TrustDecisionActions;

/// Search appears on lists at least this long (`SETTINGS_SEARCH_MIN`).
const SEARCH_MIN: usize = 20;

struct Review {
    item: String,
    review: Entity<ItemReview>,
    _subscriptions: [Subscription; 2],
}

pub struct SuggestionsPage {
    documents: Entity<AgentDocuments>,
    /// `None` until the first answer.
    statuses: Option<Vec<Status>>,
    project_file: Option<ProjectFile>,
    load_error: Option<String>,
    /// The last failed switch or decision.
    error: Option<String>,
    deciding_file: bool,
    /// Bumped per read; late answers are dropped.
    generation: u64,
    search: Entity<TextArea>,
    review: Option<Review>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for SuggestionsPage {}

impl SuggestionsPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let hub = documents.read(cx).hub().clone();
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Search suggestions")
                .accessible_name("Search prompt suggestions")
                .tab_stop()
        });
        let subscriptions = vec![
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
                HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx).detach(),
                HubEvent::WorkbenchNotice { event_type, .. }
                    if event_type.starts_with("prompt_suggestions.")
                        || event_type == "configuration.decided" =>
                {
                    this.load(cx).detach()
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            documents,
            statuses: None,
            project_file: None,
            load_error: None,
            error: None,
            deciding_file: false,
            generation: 0,
            search,
            review: None,
            _subscriptions: subscriptions,
        };
        this.load(cx).detach();
        this
    }

    pub(super) fn api(&self, cx: &App) -> Rc<dyn SettingsApi> {
        self.documents.read(cx).api()
    }

    /// The tab's project: its ID, name and directory.
    pub(super) fn project(&self, cx: &App) -> Option<(String, String, String)> {
        let documents = self.documents.read(cx);
        let id = documents.project_id()?;
        let project = documents.hub().read(cx).project(id, cx)?;
        Some((
            id.to_string(),
            project.name.clone(),
            project.directory.clone(),
        ))
    }

    pub(super) fn load(&mut self, cx: &mut Context<Self>) -> Task<()> {
        self.generation += 1;
        let generation = self.generation;
        let documents = self.documents.read(cx);
        let params = match documents.project_id() {
            Some(id) => json!({ "projectId": id }),
            None => json!({}),
        };
        let reply = documents.api().call(Method::SuggestionStatuses, params);
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match reply.and_then(|value| parse(&value)) {
                    Ok((statuses, file)) => {
                        this.statuses = Some(statuses);
                        this.project_file = file;
                        this.load_error = None;
                    }
                    Err(e) => this.load_error = Some(e),
                }
                cx.notify();
            });
        })
    }

    /// Runs the writes of one switch change in order, then reads again.
    fn change(&mut self, key: &str, layer: Layer, next: bool, cx: &mut Context<Self>) {
        let Some(status) = self.status(key) else {
            return;
        };
        let documents = self.documents.read(cx);
        let writes = status.writes(layer, next, documents.project_id());
        let api = documents.api();
        self.error = None;
        let job = async move {
            for write in writes {
                api.call(Method::SuggestionEnable, write).await?;
            }
            Ok::<_, String>(())
        }
        .boxed_local();
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.error = result.err();
                this.load(cx).detach();
            });
        })
        .detach();
    }

    /// Trusts or declines the project's enablement file as it was read.
    fn decide_file(&mut self, trusted: bool, cx: &mut Context<Self>) {
        let documents = self.documents.read(cx);
        let digest = self.project_file.as_ref().and_then(|f| f.digest.clone());
        let (Some(project), Some(digest), false) =
            (documents.project_id(), digest, self.deciding_file)
        else {
            return;
        };
        let reply = documents.api().call(
            Method::SuggestionTrustFile,
            json!({ "projectId": project, "expectedDigest": digest, "trusted": trusted }),
        );
        self.deciding_file = true;
        self.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.deciding_file = false;
                cx.emit(PageEvent::SuggestionFileDecided);
                this.error = match result {
                    Ok(value) if value["status"] == "conflict" => Some(
                        "The project's suggestion settings file changed. Review it again."
                            .to_string(),
                    ),
                    Ok(_) => None,
                    Err(e) => Some(e),
                };
                this.load(cx).detach();
            });
        })
        .detach();
    }

    fn status(&self, key: &str) -> Option<&Status> {
        self.statuses
            .as_ref()?
            .iter()
            .find(|s| s.definition_key == key)
    }

    /// The review dialog's target; built-ins have none.
    fn target(&self, status: &Status, cx: &App) -> Option<ConfigurationReviewTarget> {
        let mut target = json!({ "kind": "prompt-suggestion", "scope": "user", "id": status.name });
        match status.source_kind {
            Source::Builtin => return None,
            Source::User => {}
            Source::Project => {
                target["scope"] = "project".into();
                target["projectId"] = self.documents.read(cx).project_id()?.into();
            }
        }
        serde_json::from_value(target).ok()
    }

    /// Keeps the review of the open suggestion, when it can have one.
    fn sync_review(&mut self, item: Option<&str>, cx: &mut Context<Self>) {
        if self.review.as_ref().map(|r| r.item.as_str()) == item {
            return;
        }
        self.review = None;
        let Some(status) = item.and_then(|item| self.status(item)) else {
            return;
        };
        let (Some(target), key) = (self.target(status, cx), status.definition_key.clone()) else {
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
            item: key,
            review,
            _subscriptions: subscriptions,
        });
    }

    /// The layer switches of `status`, without the pending state a list row
    /// shows.
    fn switches(&self, status: &Status, cx: &mut Context<Self>) -> LayerSwitches {
        let documents = self.documents.read(cx);
        let project = documents.project_name(cx);
        let locked = self.project_file.as_ref().is_some_and(ProjectFile::locks);
        let values = status.switches();
        let mut switches = LayerSwitches::new(
            SharedString::from(format!("suggestion-{}", status.definition_key)),
            format!("{} prompt suggestion", status.label),
            values.user,
        )
        .project_only(status.source_kind == Source::Project)
        .locked(locked)
        .inapplicable(
            status.overridden_by == Some(Source::Project) && status.source_kind != Source::Project,
        );
        if let Some(project) = project {
            switches = switches.project(project, values.project, values.project_set);
        }
        let (page, key) = (cx.weak_entity(), status.definition_key.clone());
        switches.on_change(move |layer, next, _, cx| {
            let _ = page.update(cx, |this, cx| this.change(&key, layer, next, cx));
        })
    }

    fn badges(status: &Status) -> Vec<TipBadge> {
        let mut badges = Vec::new();
        if let Some(by) = status.overridden_by {
            badges.push(TipBadge::new(
                SharedString::from(format!("replaced-{}", status.definition_key)),
                if by == Source::Project {
                    "Replaced in project"
                } else {
                    "Replaced by your copy"
                },
                "A suggestion with the same name is used instead of this one.",
            ));
        }
        let (text, tip, tone) = status.badge();
        badges.push(
            TipBadge::new(
                SharedString::from(format!("trust-{}", status.definition_key)),
                text,
                tip,
            )
            .tone(tone),
        );
        badges
    }

    fn item(&self, status: &Status, cx: &mut Context<Self>) -> PageItem {
        let mut item = PageItem::new(
            SharedString::from(format!("suggestion-row-{}", status.definition_key)),
            status.label.clone(),
        )
        .icon(IconName::Lightbulb)
        .muted(status.overridden_by.is_some());
        if let Some(summary) = status
            .description
            .clone()
            .or_else(|| status.condition_summary.clone())
        {
            item = item.summary(summary);
        }
        for badge in Self::badges(status) {
            item = item.badge(badge);
        }
        if status.awaits_review() {
            let (page, key) = (cx.weak_entity(), status.definition_key.clone());
            item =
                item.problem("Waiting for your review")
                    .problem_action("Review", move |_, cx| {
                        let _ = page.update(cx, |this, cx| this.review_row(&key, cx));
                    });
        }
        item = item.meta(self.switches(status, cx).pending(status.awaits_review()));
        let (page, key) = (cx.weak_entity(), status.definition_key.clone());
        item.on_open(format!("Open {}", status.label), move |_, cx| {
            let key = key.clone();
            let _ = page.update(cx, |_, cx| cx.emit(PageEvent::Open(key)));
        })
    }

    /// A row's Review opens the shared dialog; without a file to review, the
    /// suggestion's page.
    fn review_row(&mut self, key: &str, cx: &mut Context<Self>) {
        let target = self.status(key).and_then(|s| self.target(s, cx));
        match target {
            Some(target) => {
                let hub = self.documents.read(cx).hub().clone();
                hub.update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
            }
            None => cx.emit(PageEvent::Open(key.to_string())),
        }
    }

    /// The project file's decision, then what failed.
    fn notices(&self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = Vec::new();
        let project = self.documents.read(cx).project_name(cx);
        let decision = self.project_file.as_ref().and_then(ProjectFile::decision);
        if let (Some(state), Some(_)) = (decision, project) {
            let (trust, decline, revoke) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
            let actions = TrustDecisionActions::new("suggestion-file", state)
                .busy(self.deciding_file)
                .on_trust(move |_, cx| {
                    let _ = trust.update(cx, |this, cx| this.decide_file(true, cx));
                })
                .on_decline(move |_, cx| {
                    let _ = decline.update(cx, |this, cx| this.decide_file(false, cx));
                })
                .on_revoke(move |_, cx| {
                    let _ = revoke.update(cx, |this, cx| this.decide_file(false, cx));
                });
            let callout = file_review_callout(
                "suggestion-file-review",
                state,
                "This project's suggestion settings file",
                "the project uses your settings and its column is locked",
                false,
                None,
                true,
                actions,
            );
            blocks.extend(callout.map(|c| ("", c)));
        }
        if let Some(error) = self.error.clone().or_else(|| self.load_error.clone()) {
            let page = cx.weak_entity();
            let callout = Callout::new("suggestions-error", Tone::Destructive, error).action(
                Button::new("suggestions-retry", "Retry")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |this, cx| {
                            this.error = None;
                            this.load(cx).detach();
                        });
                    }),
            );
            blocks.push(("", callout.into_any_element()));
        }
        blocks
    }

    fn list(&mut self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let Some(statuses) = self.statuses.clone() else {
            let mut blocks = self.notices(cx);
            if self.load_error.is_none() {
                blocks.push(("", EmptyState::new("Loading…", "").into_any_element()));
            }
            return blocks;
        };
        let mut blocks = Vec::new();
        let mut query = String::new();
        if statuses.len() >= SEARCH_MIN {
            query = self.search.read(cx).text().trim().to_string();
            blocks.push((
                "",
                div()
                    .w(rems(20.))
                    .max_w_full()
                    .child(SearchField::new(&self.search))
                    .into_any_element(),
            ));
        }
        blocks.extend(self.notices(cx));
        let project = self.documents.read(cx).project_name(cx);
        let locked = self.project_file.as_ref().is_some_and(ProjectFile::locks);
        for (source, origin, empty) in [
            (
                Source::Project,
                Origin::Project,
                Some("No suggestions have been created for this project."),
            ),
            (
                Source::User,
                Origin::User,
                Some("No user suggestions have been created."),
            ),
            (Source::Builtin, Origin::Builtin, None),
        ] {
            if source == Source::Project && project.is_none() {
                continue;
            }
            let items: Vec<PageItem> = of_source(&statuses, source, &query)
                .into_iter()
                .map(|status| self.item(status, cx))
                .collect();
            let mut group = OriginGroup::new(origin, project.clone())
                .locked(locked)
                .rows(items);
            if let Some(empty) = empty.filter(|_| query.is_empty()) {
                let layer = if source == Source::Project {
                    Layer::Project
                } else {
                    Layer::User
                };
                let page = cx.weak_entity();
                let new = Button::new(
                    if layer == Layer::Project {
                        "suggestion-new-project"
                    } else {
                        "suggestion-new-user"
                    },
                    "New suggestion",
                )
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .on_click(move |_, window: &mut Window, cx| {
                    let _ = page.update(cx, |this, cx| this.new_suggestion(layer, window, cx));
                });
                group = group.empty(
                    empty,
                    "Create one to offer your own prompt in the composer.",
                    Some(new.into_any_element()),
                );
            }
            blocks.push(("", group.into_any_element()));
        }
        blocks
    }

    /// One suggestion's page.
    fn detail(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = Vec::new();
        let Some(status) = self.status(key).cloned() else {
            blocks.extend(self.notices(cx));
            let (title, text) = match self.statuses {
                Some(_) => (
                    "Suggestion not found",
                    format!("No prompt suggestion is registered as “{key}”."),
                ),
                None => ("Loading…", String::new()),
            };
            blocks.push(("", EmptyState::new(title, text).card().into_any_element()));
            return blocks;
        };
        if !status.stale && !status.awaits_review() {
            let documents = self.documents.read(cx);
            let project = documents.project_name(cx);
            let locked = self.project_file.as_ref().is_some_and(ProjectFile::locks);
            let switches = self.switches(&status, cx);
            blocks.push((
                "",
                layer_enabled_table(
                    "Offer this suggestion in the composer.",
                    project,
                    status.source_kind == Source::Project,
                    locked,
                    switches,
                ),
            ));
        }
        blocks.extend(self.notices(cx));
        let review = self.review.as_ref().map(|r| r.review.clone());
        if let Some(review) = &review {
            blocks.extend(item_review_callout(review, "it is not shown", cx).map(|c| ("", c)));
        }
        let origin = match status.source_kind {
            Source::Builtin => "Built-in",
            Source::Project => "Project",
            Source::User => "User",
        };
        blocks.push((
            "",
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(Badge::new(origin))
                .children(Self::badges(&status))
                .into_any_element(),
        ));
        let muted = cx.theme().colors.text.muted;
        if let Some(conditions) = status.condition_summary.clone() {
            let section = SettingsSection::new("suggestion-conditions", "Conditions")
                .row(div().px_3().py_2().text_color(muted).child(conditions));
            blocks.push(("", section.into_any_element()));
        }
        if let Some(prompt) = status.prompt_preview.clone() {
            let section = SettingsSection::new("suggestion-prompt", "Prompt")
                .row(div().w_full().px_3().py_2().child(prompt));
            blocks.push(("", section.into_any_element()));
        }
        if status.source_kind != Source::Builtin {
            let path = status.path.clone();
            blocks.push((
                "",
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .text_color(muted)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_mono()
                            .child(status.path.clone()),
                    )
                    .child(
                        IconButton::new(
                            "suggestion-copy-path",
                            IconName::Copy,
                            "Copy suggestion path",
                        )
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(path.clone()))
                        }),
                    )
                    .into_any_element(),
            ));
        }
        if let Some(review) = &review {
            blocks.extend(item_review_sections(review, window, cx));
        }
        blocks
    }
}

fn parse(value: &Value) -> Result<(Vec<Status>, Option<ProjectFile>), String> {
    let statuses = serde_json::from_value(value["statuses"].clone())
        .map_err(|e| format!("promptSuggestion.statuses.list: {e}"))?;
    let file = serde_json::from_value(value["projectFile"].clone()).ok();
    Ok((statuses, file))
}

impl SettingsPage for SuggestionsPage {
    fn header(
        &mut self,
        item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        if let Some(item) = item {
            let status = self.status(item);
            return PageHeader {
                title: Some(
                    status
                        .map_or_else(|| item.to_string(), |s| s.label.clone())
                        .into(),
                ),
                description: status.and_then(|s| s.description.clone()).map(Into::into),
                actions: Vec::new(),
            };
        }
        let page = cx.weak_entity();
        let project = self.documents.read(cx).project_id().is_some();
        let new = LevelMenu::new("suggestion-new", "New suggestion")
            .icon(IconName::Plus)
            .project(project)
            .on_select(move |layer, window, cx| {
                let _ = page.update(cx, |this, cx| this.new_suggestion(layer, window, cx));
            });
        PageHeader {
            title: None,
            description: None,
            actions: vec![new.into_any_element()],
        }
    }

    fn blocks(
        &mut self,
        item: Option<&str>,
        _layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        self.sync_review(item, cx);
        match item {
            Some(item) => self.detail(item, window, cx),
            None => self.list(cx),
        }
    }

    fn ready(&self, _cx: &App) -> bool {
        self.statuses.is_some()
    }
}
