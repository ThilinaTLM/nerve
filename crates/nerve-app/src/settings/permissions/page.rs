//! Settings › Permissions (the web's `PermissionsSettingsPage` and
//! `PermissionRuleSetDetail`): the rule sets, and one rule set with its own
//! rules, the user's and the project's overrides, and what waits for review.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement,
    SharedString, Styled, Subscription, Window, div,
};
use nerve_client::contracts::{
    ConfigurationResource, ConfigurationResourceKind, ConfigurationReviewTarget, TrustState,
};
use nerve_ui::components::{
    Badge, Callout, EmptyState, PageItem, PageList, SettingsSection, TipBadge,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::dialog::RuleDialog;
use super::rules::{self, Origin as Level};
use super::state::Permissions;
use crate::hub::{Hub, HubEvent};
use crate::settings::documents::AgentDocuments;
use crate::settings::item_review::ItemReview;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::store::{SettingsStore, settings_store};
use crate::settings::ui::{
    Origin, OriginGroup, file_review_callout, item_review_callout, item_review_sections,
};
use crate::trust::{TrustDecisionActions, TrustStateBadge};

const PERMISSIONS_FILE: &str = "permissions.json";

/// The decision the lists show on an item that waits or was declined.
fn pending_state(
    resources: &[ConfigurationResource],
    kind: ConfigurationResourceKind,
    id: &str,
) -> Option<TrustState> {
    // The generated resource types are read as JSON: the fields are the same
    // as the web's.
    resources.iter().find_map(|resource| {
        let value = serde_json::to_value(resource).ok()?;
        let wanted = serde_json::to_value(kind).ok()?;
        if value["kind"] != wanted || value["scope"] != "user" || value["id"] != id {
            return None;
        }
        match value["state"].as_str() {
            Some("needs_review") => Some(TrustState::NeedsReview),
            Some("declined") => Some(TrustState::Declined),
            _ => None,
        }
    })
}

fn trust_status(configuration: &Value) -> Option<TrustState> {
    match configuration["projectTrust"]["status"].as_str() {
        Some("needs_review") => Some(TrustState::NeedsReview),
        Some("declined") => Some(TrustState::Declined),
        Some("trusted") => Some(TrustState::Trusted),
        _ => None,
    }
}

fn target(value: Value) -> Option<ConfigurationReviewTarget> {
    serde_json::from_value(value).ok()
}

pub struct PermissionsPage {
    hub: Entity<Hub>,
    documents: Entity<AgentDocuments>,
    state: Entity<Permissions>,
    store: Entity<SettingsStore>,
    /// The decisions on the two `permissions.json` files and on the open user
    /// rule set, read when the page needs them.
    project_file: Option<(Entity<ItemReview>, Subscription)>,
    user_file: Option<(Entity<ItemReview>, Subscription)>,
    rule_set: Option<(String, Entity<ItemReview>, Subscription)>,
    /// The attention model's permission items at the last read.
    known: Vec<Value>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for PermissionsPage {}

impl PermissionsPage {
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
        let state = cx.new(|cx| Permissions::new(api, project, cx));
        let store = settings_store(&hub, cx);
        let attention = hub.read(cx).attention.clone();
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.subscribe(&hub, |this: &mut Self, _, event: &HubEvent, cx| {
                let decided = matches!(event, HubEvent::WorkbenchNotice { event_type, .. }
                    if event_type == "configuration.decided");
                if decided || matches!(event, HubEvent::Connected) {
                    this.reload(cx);
                }
            }),
            // Files change without an event; the attention model reads them
            // again when it learns of it.
            cx.observe(&attention, |this: &mut Self, _, cx| {
                let known = this.permission_items(cx);
                if this.known != known {
                    this.known = known;
                    this.reload(cx);
                }
                cx.notify();
            }),
        ];
        let mut this = Self {
            hub,
            documents,
            state,
            store,
            project_file: None,
            user_file: None,
            rule_set: None,
            known: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.known = this.permission_items(cx);
        this
    }

    fn permission_items(&self, cx: &App) -> Vec<Value> {
        self.hub
            .read(cx)
            .attention
            .read(cx)
            .resources()
            .iter()
            .filter_map(|resource| serde_json::to_value(resource).ok())
            .filter(|r| r["kind"] == "rule-set" || r["kind"] == "permission-overlay")
            .collect()
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.load(cx));
        let reviews = [
            self.project_file.as_ref().map(|(review, _)| review),
            self.user_file.as_ref().map(|(review, _)| review),
            self.rule_set.as_ref().map(|(_, review, _)| review),
        ];
        for review in reviews.into_iter().flatten().cloned().collect::<Vec<_>>() {
            review.update(cx, |review, cx| review.load(cx));
        }
    }

    fn review(
        &self,
        target: ConfigurationReviewTarget,
        cx: &mut Context<Self>,
    ) -> (Entity<ItemReview>, Subscription) {
        let (hub, api) = (self.hub.clone(), self.documents.read(cx).api());
        let review = cx.new(|cx| ItemReview::new(hub, api, target, cx));
        let subscription = cx.observe(&review, |_, _, cx| cx.notify());
        (review, subscription)
    }

    fn file_target(&self, level: Level, cx: &App) -> Option<ConfigurationReviewTarget> {
        let mut value = json!({
            "kind": "permission-overlay",
            "scope": level.key(),
            "id": PERMISSIONS_FILE,
        });
        if level == Level::Project {
            value["projectId"] = self.state.read(cx).project_id()?.into();
        }
        target(value)
    }

    fn project_name(&self, cx: &App) -> Option<SharedString> {
        self.documents.read(cx).project_name(cx)
    }

    fn default_id(&self, cx: &App) -> Option<String> {
        self.store
            .read(cx)
            .draft()
            .and_then(|draft| draft["defaultPermissionRuleSetId"].as_str())
            .map(str::to_string)
    }

    fn badges(&self, item: PageItem, rule_set: &Value, default: bool) -> PageItem {
        let id = rule_set["id"].as_str().unwrap_or_default().to_string();
        let mut item = item;
        if default {
            item = item.badge(
                TipBadge::new(
                    SharedString::from(format!("rules-default-{id}")),
                    "Default",
                    "Used when a conversation doesn't choose a rule set. Change it in General.",
                )
                .tone(Tone::Brand),
            );
        }
        if rule_set["enabled"] == false {
            item = item.badge(Badge::new("Disabled"));
        }
        item
    }

    /// The decision on a `permissions.json`, when it has one to show.
    fn file_callout(&mut self, level: Level, cx: &mut Context<Self>) -> Option<AnyElement> {
        let file = self.file_target(level, cx)?;
        let resources = self.hub.read(cx).attention.read(cx).resources();
        let (slot, state) = match level {
            Level::Project => {
                self.project_name(cx)?;
                let state = self.state.read(cx).configuration().and_then(trust_status);
                (self.project_file.is_some() || state.is_some(), state)
            }
            Level::User => {
                let pending = pending_state(
                    resources,
                    ConfigurationResourceKind::PermissionOverlay,
                    PERMISSIONS_FILE,
                );
                (true, pending)
            }
        };
        if !slot {
            return None;
        }
        let missing = match level {
            Level::Project => self.project_file.is_none(),
            Level::User => self.user_file.is_none(),
        };
        if missing {
            let review = self.review(file.clone(), cx);
            match level {
                Level::Project => self.project_file = Some(review),
                Level::User => self.user_file = Some(review),
            }
        }
        let review = match level {
            Level::Project => &self.project_file,
            Level::User => &self.user_file,
        }
        .as_ref()?
        .0
        .clone();
        let item = review.read(cx);
        let (busy, changed) = (item.busy(), item.changed_since_decision());
        let error = item.notice().or(item.error()).map(str::to_string);
        // The user's file has no state of its own: what waits, else what its
        // review says unless trusted.
        let state = match level {
            Level::Project => state,
            Level::User => state.or(item.state().filter(|s| *s != TrustState::Trusted)),
        }?;
        let (subject, effect, id) = match level {
            Level::Project => (
                "This project's permission rules file",
                "its rule overrides don't apply",
                "project-permissions-file",
            ),
            Level::User => (
                "Your permission rules file",
                "the last version you trusted stays in effect",
                "user-permissions-file",
            ),
        };
        let hub = self.hub.clone();
        let (decline, revoke) = (review.clone(), review);
        let mut actions = TrustDecisionActions::new(id, state)
            .busy(busy)
            .on_trust(move |_, cx| {
                let file = file.clone();
                hub.update(cx, |hub, cx| hub.open_review(vec![file], 0, cx));
            })
            .on_decline(move |_, cx| decline.update(cx, |r, cx| r.decline(cx)));
        if level == Level::Project {
            actions = actions.on_revoke(move |_, cx| revoke.update(cx, |r, cx| r.decline(cx)));
        }
        let changed = changed && level == Level::User;
        file_review_callout(
            id,
            state,
            subject,
            effect,
            changed,
            error,
            level == Level::Project,
            actions,
        )
    }

    fn notices(&mut self, item: Option<&str>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notices = Vec::new();
        if let Some(error) = self.state.read(cx).error() {
            let state = self.state.clone();
            notices.push(
                Callout::new("permissions-error", Tone::Destructive, error.to_string())
                    .action(
                        Button::new("permissions-retry", "Retry")
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .on_click(move |_, _, cx| state.update(cx, |s, cx| s.load(cx))),
                    )
                    .into_any_element(),
            );
        }
        if item.is_none() {
            notices.extend(self.file_callout(Level::Project, cx));
            notices.extend(self.file_callout(Level::User, cx));
        }
        notices
    }

    fn diagnostics(&self, cx: &App) -> Vec<AnyElement> {
        let Some(configuration) = self.state.read(cx).configuration() else {
            return Vec::new();
        };
        configuration["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .enumerate()
            .map(|(ix, text)| {
                Callout::new(
                    SharedString::from(format!("permissions-diagnostic-{ix}")),
                    Tone::Warning,
                    text.to_string(),
                )
                .into_any_element()
            })
            .collect()
    }

    fn rule_sets(&self, cx: &App) -> Vec<Value> {
        self.state
            .read(cx)
            .configuration()
            .and_then(|c| c["ruleSets"].as_array())
            .cloned()
            .unwrap_or_default()
    }

    fn row(&self, rule_set: &Value, cx: &mut Context<Self>) -> PageItem {
        let text = |key: &str| rule_set[key].as_str().unwrap_or_default().to_string();
        let (id, name) = (text("id"), text("name"));
        let builtin = rule_set["source"] == "builtin";
        let waiting = (!builtin)
            .then(|| {
                pending_state(
                    self.hub.read(cx).attention.read(cx).resources(),
                    ConfigurationResourceKind::RuleSet,
                    &id,
                )
            })
            .flatten();
        let summary = self
            .state
            .read(cx)
            .configuration()
            .map(|c| rules::overlay_summary(c, &id))
            .unwrap_or_default();
        let page = cx.weak_entity();
        let open = id.clone();
        let mut item = PageItem::new(format!("rule-set-{id}"), name.clone())
            .summary(summary)
            .on_open(format!("Open {name}"), move |_, cx| {
                let open = open.clone();
                page.update(cx, |_, cx| cx.emit(PageEvent::Open(open))).ok();
            });
        if waiting == Some(TrustState::Declined) {
            item = item.badge(TrustStateBadge::new(
                SharedString::from(format!("rules-declined-{id}")),
                TrustState::Declined,
            ));
        }
        item = self.badges(item, rule_set, self.default_id(cx).as_ref() == Some(&id));
        if waiting == Some(TrustState::NeedsReview) {
            let hub = self.hub.clone();
            item = item.problem("Waiting for your review");
            if let Some(review) = target(json!({ "kind": "rule-set", "scope": "user", "id": id })) {
                item = item.problem_action("Review", move |_, cx| {
                    let review = review.clone();
                    hub.update(cx, |hub, cx| hub.open_review(vec![review], 0, cx));
                });
            }
        }
        item
    }

    fn list_blocks(&mut self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let mut blocks: Vec<(&'static str, AnyElement)> = self
            .notices(None, cx)
            .into_iter()
            .chain(self.diagnostics(cx))
            .map(|notice| ("", notice))
            .collect();
        if self.state.read(cx).configuration().is_none() {
            if self.state.read(cx).error().is_none() {
                blocks.push(("", loading("Loading rule sets").into_any_element()));
            }
            return blocks;
        }
        let rule_sets = self.rule_sets(cx);
        for (origin, builtin) in [(Origin::User, false), (Origin::Builtin, true)] {
            let rows: Vec<PageItem> = rule_sets
                .iter()
                .filter(|set| (set["source"] == "builtin") == builtin)
                .map(|set| self.row(set, cx))
                .collect();
            if !rows.is_empty() {
                blocks.push((
                    "",
                    OriginGroup::new(origin, None).rows(rows).into_any_element(),
                ));
            }
        }
        blocks
    }

    /// The rules one level adds to a rule set.
    fn overrides(&self, level: Level, rule_set: &Value, cx: &mut Context<Self>) -> AnyElement {
        let id = rule_set["id"].as_str().unwrap_or_default().to_string();
        let name = rule_set["name"].as_str().unwrap_or_default().to_string();
        let state = self.state.read(cx);
        let configuration = state.configuration().cloned().unwrap_or(Value::Null);
        let status = configuration["projectTrust"]["status"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let project = level == Level::Project;
        let decision = trust_status(&configuration).filter(|_| project);
        let undecided = matches!(
            decision,
            Some(TrustState::NeedsReview | TrustState::Declined)
        );
        let locked = project && (undecided || status == "invalid");
        let overrides = rules::overrides_for(&configuration, level, &id);

        let add = {
            let (page, rule_set) = (cx.weak_entity(), (id.clone(), name.clone()));
            Button::new(
                SharedString::from(format!("add-{}-rule", level.key())),
                "Add rule",
            )
            .icon(IconName::Plus)
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .disabled(locked)
            .on_click(move |_, window, cx| {
                let rule_set = rule_set.clone();
                page.update(cx, |page, cx| {
                    RuleDialog::open(page.state.clone(), level, rule_set, None, window, cx)
                })
                .ok();
            })
        };
        let badge = if project && status == "invalid" {
            Some(
                Badge::new("Invalid file")
                    .tone(Tone::Destructive)
                    .into_any_element(),
            )
        } else {
            decision
                .map(|state| TrustStateBadge::new("project-rules-trust", state).into_any_element())
        };
        let title = if project {
            "Project overrides"
        } else {
            "User overrides"
        };
        let mut section = SettingsSection::new(
            SharedString::from(format!("{}-overrides", level.key())),
            title,
        )
        .action(h_flex().gap_2().children(badge).child(add))
        .bare();
        if let Some(decision) = decision.filter(|_| undecided) {
            section = section.row(self.locked_note(decision, &configuration, cx));
        }
        if overrides.is_empty() {
            let text = format!(
                "No {} overrides. This rule set applies without changes here.",
                level.key()
            );
            return section
                .row(div().text_color(cx.theme().colors.text.muted).child(text))
                .into_any_element();
        }
        let mut list = PageList::new(
            SharedString::from(format!("{}-override-list", level.key())),
            format!("{} overrides for {name}", level.key()),
        );
        for rule in overrides {
            let rule_id = rule["id"].as_str().unwrap_or_default().to_string();
            let (page, rule_set, edited) =
                (cx.weak_entity(), (id.clone(), name.clone()), rule.clone());
            let edit = IconButton::new(
                SharedString::from(format!("edit-{}-{rule_id}", level.key())),
                IconName::Pencil,
                format!("Edit rule {rule_id}"),
            )
            .tooltip(None)
            .disabled(undecided)
            .on_click(move |_, window, cx| {
                let (rule_set, edited) = (rule_set.clone(), edited.clone());
                page.update(cx, |page, cx| {
                    RuleDialog::open(
                        page.state.clone(),
                        level,
                        rule_set,
                        Some(edited),
                        window,
                        cx,
                    )
                })
                .ok();
            });
            list = list.row(rule_item(&format!("{}-{rule_id}", level.key()), rule).action(edit));
        }
        section.row(list).into_any_element()
    }

    /// Why the project's rules don't apply, with the decision.
    fn locked_note(
        &self,
        decision: TrustState,
        configuration: &Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = if decision == TrustState::Declined {
            "You declined the project's file, so these rules don't apply.".to_string()
        } else {
            let reason = configuration["projectTrust"]["reason"]
                .as_str()
                .unwrap_or("The file has not been trusted.");
            format!(
                "{reason} Review the rules, then trust the file to apply them and enable editing."
            )
        };
        let color = if decision == TrustState::NeedsReview {
            cx.theme().status(Tone::Warning).fg
        } else {
            cx.theme().colors.text.muted
        };
        let review = self.project_file.as_ref().map(|(review, _)| review.clone());
        let busy = review.as_ref().is_some_and(|r| r.read(cx).busy());
        let file = self.file_target(Level::Project, cx);
        let hub = self.hub.clone();
        let mut actions = TrustDecisionActions::new("project-rules-decision", decision)
            .busy(busy)
            .on_trust(move |_, cx| {
                if let Some(file) = file.clone() {
                    hub.update(cx, |hub, cx| hub.open_review(vec![file], 0, cx));
                }
            });
        if let Some(review) = review {
            actions = actions.on_decline(move |_, cx| review.update(cx, |r, cx| r.decline(cx)));
        }
        h_flex()
            .w_full()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .child(div().flex_1().min_w_0().text_color(color).child(text))
            .child(actions)
            .into_any_element()
    }

    fn detail_blocks(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        // The project file's decision backs the locked section.
        let _ = self.file_callout(Level::Project, cx);
        let mut blocks: Vec<(&'static str, AnyElement)> = self
            .notices(Some(id), cx)
            .into_iter()
            .map(|notice| ("", notice))
            .collect();
        let rule_set = self.rule_sets(cx).into_iter().find(|set| set["id"] == id);
        let builtin = rule_set
            .as_ref()
            .is_some_and(|set| set["source"] == "builtin");
        if rule_set.is_some() && !builtin {
            if self.rule_set.as_ref().is_none_or(|(known, ..)| known != id)
                && let Some(review) =
                    target(json!({ "kind": "rule-set", "scope": "user", "id": id }))
            {
                let (review, subscription) = self.review(review, cx);
                self.rule_set = Some((id.to_string(), review, subscription));
            }
        } else {
            self.rule_set = None;
        }
        let review = self.rule_set.as_ref().map(|(_, review, _)| review.clone());
        if let Some(review) = &review
            && review
                .read(cx)
                .state()
                .is_some_and(|s| s != TrustState::Trusted)
        {
            let effect = "it can't be selected; where it is the default, the last version you \
                          trusted stays in effect";
            blocks.extend(item_review_callout(review, effect, cx).map(|c| ("", c)));
        }
        blocks.extend(self.diagnostics(cx).into_iter().map(|notice| ("", notice)));
        let Some(rule_set) = rule_set else {
            if self.state.read(cx).configuration().is_some() {
                blocks.push((
                    "",
                    EmptyState::new(
                        "Rule set not found",
                        format!("No rule set is registered as “{id}”."),
                    )
                    .card()
                    .into_any_element(),
                ));
            } else if self.state.read(cx).error().is_none() {
                blocks.push(("", loading("Loading rule set").into_any_element()));
            }
            return blocks;
        };
        blocks.push(("", self.facts(&rule_set, cx)));
        let own = rule_set["rules"].as_array().cloned().unwrap_or_default();
        if !own.is_empty() {
            let name = rule_set["name"].as_str().unwrap_or_default();
            let mut list = PageList::new("rule-set-rules", format!("Rules in {name}"));
            for rule in &own {
                let rule_id = rule["id"].as_str().unwrap_or_default();
                list = list.row(rule_item(&format!("own-{rule_id}"), rule));
            }
            blocks.push((
                "rules",
                SettingsSection::new("rules", "Rules")
                    .description(
                        "Its own rules, read-only. Overrides below take precedence by priority.",
                    )
                    .bare()
                    .row(list)
                    .into_any_element(),
            ));
        }
        blocks.push(("user-overrides", self.overrides(Level::User, &rule_set, cx)));
        if self.project_name(cx).is_some() {
            blocks.push((
                "project-overrides",
                self.overrides(Level::Project, &rule_set, cx),
            ));
        }
        if let Some(review) = &review {
            blocks.extend(item_review_sections(review, window, cx));
        }
        blocks
    }

    /// Where the rule set comes from and what it is for.
    fn facts(&self, rule_set: &Value, cx: &App) -> AnyElement {
        let id = rule_set["id"].as_str().unwrap_or_default();
        let source = if rule_set["source"] == "builtin" {
            "Built-in"
        } else {
            "User"
        };
        let note = if id == "baseline" {
            "Always applied underneath the selected rule set."
        } else {
            "Selectable for conversations and agent profiles."
        };
        let default = self.default_id(cx).as_deref() == Some(id);
        let mut facts = h_flex()
            .flex_wrap()
            .gap_2()
            .text_color(cx.theme().colors.text.muted)
            .child(Badge::new(source));
        if default {
            facts = facts.child(
                TipBadge::new(
                    "rule-set-default",
                    "Default",
                    "Used when a conversation doesn't choose a rule set. Change it in General.",
                )
                .tone(Tone::Brand),
            );
        }
        if rule_set["enabled"] == false {
            facts = facts.child(Badge::new("Disabled"));
        }
        facts.child(note).into_any_element()
    }
}

fn loading(title: &'static str) -> EmptyState {
    EmptyState::new(title, "Fetching permission rule sets and overrides.").card()
}

/// One rule as a row. It is shown, not opened.
fn rule_item(key: &str, rule: &Value) -> PageItem {
    let mut item = PageItem::new(format!("rule-{key}"), rules::title(rule))
        .summary(rules::summary(rule))
        .no_chevron();
    if rule["enforcement"] == "guardrail" {
        item = item.badge(Badge::new("Guardrail"));
    }
    if rule["enabled"] != true {
        item = item.badge(Badge::new("Disabled"));
    }
    item
}

impl SettingsPage for PermissionsPage {
    fn header(
        &mut self,
        item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let Some(id) = item else {
            return PageHeader::default();
        };
        let rule_set = self.rule_sets(cx).into_iter().find(|set| set["id"] == id);
        let text = |key: &str| {
            rule_set
                .as_ref()
                .and_then(|set| set[key].as_str())
                .map(|t| SharedString::from(t.to_string()))
        };
        PageHeader {
            title: Some(text("name").unwrap_or_else(|| id.to_string().into())),
            description: text("description"),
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
            Some(id) => self.detail_blocks(id, window, cx),
            None => self.list_blocks(cx),
        }
    }

    fn ready(&self, cx: &App) -> bool {
        self.state.read(cx).configuration().is_some()
    }
}
