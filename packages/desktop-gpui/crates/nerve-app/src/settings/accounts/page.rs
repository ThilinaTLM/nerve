//! Settings › Accounts (the web's `AccountsSettingsPage`).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use chrono::Utc;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, IntoElement,
    ParentElement, SharedString, Styled, Subscription, WeakEntity, Window, div, rems,
};
use nerve_ui::components::{
    Badge, Callout, Confirm, ConfirmDialog, ContextMenu, EmptyState, MenuEntry, PageItem, Popover,
    PopoverPlacement, SearchField,
};
use nerve_ui::motion::Spinner;
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};
use serde_json::{Value, json};

use super::view::{
    self, Health, Owner, Row, duplicate_warning, health_label, health_summary, level_choices,
    visible_rows,
};
use crate::hub::{Hub, HubEvent};
use crate::settings::api::{Method, SettingsApi};
use crate::settings::documents::AgentDocuments;
use crate::settings::extensions::account_form::can_test;
use crate::settings::extensions::model::{Account, Accounts, ExtensionsView};
use crate::settings::page::{PageContext, PageEvent, PageLayout, SettingsPage};
use crate::settings::sign_in::{SignIn, SignInDialog};
use crate::settings::ui::{Origin, OriginGroup};

type Blocks = Vec<(&'static str, AnyElement)>;

/// A search appears once there are this many accounts.
const SEARCH_MIN: usize = 20;

pub struct AccountsPage {
    hub: Entity<Hub>,
    documents: Entity<AgentDocuments>,
    api: Rc<dyn SettingsApi>,
    accounts: Option<Accounts>,
    health: Vec<Health>,
    /// The extension that defines each kind, as the tab's project sees it.
    owners: HashMap<String, Owner>,
    search: Entity<TextArea>,
    checking: HashSet<String>,
    check_failed: HashSet<String>,
    load_error: Option<String>,
    action_error: Option<String>,
    /// The account whose action menu is open.
    menu: Option<String>,
    generation: u64,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for AccountsPage {}

fn level_name(level: &str) -> &'static str {
    if level == "user" {
        "user level"
    } else {
        "project level"
    }
}

fn reference(account: &Account) -> Value {
    json!({ "kind": account.kind, "id": account.id })
}

impl AccountsPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let (hub, api) = {
            let documents = documents.read(cx);
            (documents.hub().clone(), documents.api())
        };
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Search accounts")
                .accessible_name("Search accounts")
                .tab_stop()
        });
        let subscriptions = vec![
            cx.subscribe(&search, |_, _, event, cx| {
                if matches!(event, TextAreaEvent::Changed) {
                    cx.notify();
                }
            }),
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.subscribe(
                &hub,
                |this: &mut Self, _, event: &HubEvent, cx| match event {
                    HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx),
                    HubEvent::WorkbenchNotice { event_type, .. }
                        if matches!(
                            event_type.as_str(),
                            "accounts.changed" | "accounts.health_changed" | "extensions.changed"
                        ) =>
                    {
                        this.load(cx)
                    }
                    _ => {}
                },
            ),
        ];
        let mut this = Self {
            hub,
            documents,
            api,
            accounts: None,
            health: Vec::new(),
            owners: HashMap::new(),
            search,
            checking: HashSet::new(),
            check_failed: HashSet::new(),
            load_error: None,
            action_error: None,
            menu: None,
            generation: 0,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn project_id(&self, cx: &App) -> Option<String> {
        self.documents.read(cx).project_id().map(str::to_string)
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let target = match self.project_id(cx) {
            Some(id) => json!({ "scope": "project", "projectId": id }),
            None => json!({ "scope": "user" }),
        };
        let accounts = self.api.call(Method::AccountsList, json!({}));
        let health = self.api.call(Method::AccountsHealth, json!({}));
        let extensions = self
            .api
            .call(Method::ExtensionsGet, json!({ "target": target }));
        cx.spawn(async move |this, cx| {
            let (accounts, health, extensions) = (accounts.await, health.await, extensions.await);
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.load_error = None;
                match accounts
                    .and_then(|v| serde_json::from_value::<Accounts>(v).map_err(|e| e.to_string()))
                {
                    Ok(accounts) => this.accounts = Some(accounts),
                    Err(error) => this.load_error = Some(error),
                }
                if let Ok(value) = health {
                    this.health =
                        serde_json::from_value(value["health"].clone()).unwrap_or_default();
                }
                // Without the extensions the rows still list; they open
                // nothing.
                if let Ok(value) = extensions
                    && let Ok(view) = serde_json::from_value::<ExtensionsView>(value)
                {
                    this.owners = view
                        .extensions
                        .iter()
                        .flat_map(|e| {
                            e.account_kinds.iter().map(|kind| {
                                let owner = Owner {
                                    id: e.metadata.id.clone(),
                                    name: e.metadata.name.clone(),
                                    project_only: e.metadata.source == "project",
                                };
                                (kind.kind.clone(), owner)
                            })
                        })
                        .collect();
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn rows(&self, cx: &App) -> Vec<Row> {
        let Some(data) = &self.accounts else {
            return Vec::new();
        };
        visible_rows(data, self.project_id(cx).as_deref(), &self.owners)
    }

    // ── Actions ──────────────────────────────────────────────────────────

    /// Runs an account action, showing the server's reason when it refuses.
    fn act(&mut self, method: Method, params: Value, cx: &mut Context<Self>) {
        self.action_error = None;
        let reply = self.api.call(method, params);
        cx.notify();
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

    fn test(&mut self, account: &Account, cx: &mut Context<Self>) {
        let id = account.id.clone();
        if !self.checking.insert(id.clone()) {
            return;
        }
        self.check_failed.remove(&id);
        let reply = self.api.call(Method::AccountsTest, reference(account));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.checking.remove(&id);
                match result.and_then(|v| {
                    serde_json::from_value::<Health>(v["health"].clone()).map_err(|e| e.to_string())
                }) {
                    Ok(health) => {
                        this.health
                            .retain(|h| h.kind != health.kind || h.account_id != health.account_id);
                        this.health.push(health);
                        // The test can change the account's state.
                        this.load(cx);
                    }
                    Err(_) => {
                        this.check_failed.insert(id);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sign_in(&mut self, account: &Account, window: &mut Window, cx: &mut Context<Self>) {
        let (api, kind, id) = (self.api.clone(), account.kind.clone(), account.id.clone());
        let flow = cx.new(|cx| SignIn::account(api, &kind, &id, cx));
        let weak = cx.weak_entity();
        SignInDialog::open(
            &account.name,
            flow,
            move |cx| {
                weak.update(cx, |this, cx| this.load(cx)).ok();
            },
            window,
            cx,
        );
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
                weak.update(cx, |this, cx| this.act(method, params, cx))
                    .ok();
            },
            window,
            cx,
        );
    }

    fn duplicate(
        &mut self,
        row: &Row,
        level: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let signs_in = row.kind.as_ref().is_some_and(|k| k.signs_in());
        let project = self.project_id(cx).filter(|_| level == "project");
        let mut params = reference(&row.account);
        params["projectId"] = json!(project);
        match duplicate_warning(row, signs_in) {
            Some(warning) => self.confirm(
                Confirm {
                    title: "Duplicate a signed-in account?".into(),
                    description: Some(warning.into()),
                    confirm_label: "Duplicate".into(),
                    destructive: false,
                },
                Method::AccountsDuplicate,
                params,
                window,
                cx,
            ),
            None => self.act(Method::AccountsDuplicate, params, cx),
        }
    }

    // ── Rows ─────────────────────────────────────────────────────────────

    /// The connection status, which is also the Test button.
    fn health_button(&self, account: &Account, weak: &WeakEntity<Self>, cx: &App) -> AnyElement {
        let health = self
            .health
            .iter()
            .find(|h| h.kind == account.kind && h.account_id == account.id);
        let busy = self.checking.contains(&account.id);
        let (icon, color) = match health.map(|h| h.status.as_str()) {
            Some("verified") => (IconName::CircleCheck, TextColor::Status(Tone::Success)),
            Some("restricted" | "unreachable") => {
                (IconName::TriangleAlert, TextColor::Status(Tone::Warning))
            }
            Some("rejected") => (IconName::CircleX, TextColor::Status(Tone::Destructive)),
            Some("unavailable") => (IconName::CircleMinus, TextColor::Muted),
            _ => (IconName::RefreshCw, TextColor::Muted),
        };
        let label = match health {
            _ if busy => "Testing connection…".to_string(),
            Some(health) => {
                format!("{} · Test again", health_summary(health, Utc::now()))
            }
            None => "Not checked · Test connection".to_string(),
        };
        let _ = cx;
        let (weak, account) = (weak.clone(), account.clone());
        ButtonLike::new(
            SharedString::from(format!("test-{}", account.id)),
            label.clone(),
        )
        .size(ControlSize::Small)
        .square()
        .tooltip(label, None)
        .disabled(busy)
        .on_click(move |_: &ClickEvent, _, cx| {
            let account = account.clone();
            weak.update(cx, |this, cx| this.test(&account, cx)).ok();
        })
        .child(if busy {
            Spinner::new().into_any_element()
        } else {
            Icon::new(icon).color(color).into_any_element()
        })
        .into_any_element()
    }

    fn more_menu(&self, row: &Row, has_project: bool, cx: &mut Context<Self>) -> AnyElement {
        let account = row.account.clone();
        let id = account.id.clone();
        let open = self.menu.as_deref() == Some(&id);
        let weak = cx.weak_entity();
        let trigger = IconButton::new(
            SharedString::from(format!("more-{id}")),
            IconName::Ellipsis,
            format!("More actions for {}", account.name),
        )
        .size(ControlSize::Small)
        .selected(open)
        .on_click({
            let (weak, id) = (weak.clone(), id.clone());
            move |_, _, cx| {
                let id = id.clone();
                weak.update(cx, |this, cx| {
                    this.menu = (this.menu.as_ref() != Some(&id)).then_some(id);
                    cx.notify();
                })
                .ok();
            }
        });
        let popover = Popover::new(SharedString::from(format!("more-{id}-popover")), trigger)
            .placement(PopoverPlacement::BelowEnd)
            .on_dismiss({
                let weak = weak.clone();
                move |_, cx| {
                    weak.update(cx, |this, cx| {
                        this.menu = None;
                        cx.notify();
                    })
                    .ok();
                }
            });
        if !open {
            return popover.into_any_element();
        }
        let choices = level_choices(row, has_project);
        let mut entries = Vec::new();
        if row.kind.as_ref().is_some_and(|k| k.signs_in()) {
            let (weak, account) = (weak.clone(), account.clone());
            entries.push(MenuEntry::item("Sign in again", move |window, cx| {
                weak.update(cx, |this, cx| this.sign_in(&account, window, cx))
                    .ok();
            }));
        }
        if let Some(level) = choices.move_to {
            let weak = weak.clone();
            let mut params = reference(&account);
            params["projectId"] = json!(self.project_id(cx).filter(|_| level == "project"));
            entries.push(MenuEntry::item(
                format!("Move to {}", level_name(level)),
                move |_, cx| {
                    let params = params.clone();
                    weak.update(cx, |this, cx| this.act(Method::AccountsMove, params, cx))
                        .ok();
                },
            ));
        }
        for level in choices.duplicate {
            let (weak, row) = (weak.clone(), row.clone());
            entries.push(
                MenuEntry::item(
                    format!("Duplicate to {}", level_name(level)),
                    move |window, cx| {
                        weak.update(cx, |this, cx| this.duplicate(&row, level, window, cx))
                            .ok();
                    },
                )
                .icon(IconName::Copy),
            );
        }
        entries.push(MenuEntry::Separator);
        {
            let (weak, account) = (weak.clone(), account.clone());
            entries.push(MenuEntry::item("Clear credentials", move |window, cx| {
                let confirm = Confirm {
                    title: "Clear credentials?".into(),
                    description: Some(
                        format!(
                            "Forget the stored credentials of “{}”? The account stays and needs \
                             credentials again.",
                            account.name
                        )
                        .into(),
                    ),
                    confirm_label: "Clear credentials".into(),
                    destructive: true,
                };
                let params = reference(&account);
                weak.update(cx, |this, cx| {
                    this.confirm(confirm, Method::AccountsClear, params, window, cx)
                })
                .ok();
            }));
        }
        let dismiss = weak.clone();
        let menu = ContextMenu::new(format!("account-{id}-menu"), entries)
            .aria_label(format!("More actions for {}", account.name))
            .focus_first()
            .on_dismiss(move |_, cx| {
                dismiss
                    .update(cx, |this, cx| {
                        this.menu = None;
                        cx.notify();
                    })
                    .ok();
            });
        popover
            .content(div().min_w(rems(15.)).child(menu))
            .into_any_element()
    }

    fn row(&self, row: &Row, has_project: bool, cx: &mut Context<Self>) -> PageItem {
        let account = &row.account;
        let weak = cx.weak_entity();
        let summary = [
            row.owner.as_ref().map(|o| o.name.clone()),
            view::summary(row),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let testable = row.kind.as_ref().is_some_and(|k| can_test(k, account));
        let status = self
            .health
            .iter()
            .find(|h| h.kind == account.kind && h.account_id == account.id)
            .map(|h| h.status.as_str());
        let failed_check = self.check_failed.contains(&account.id);
        let problem = if row.kind.is_some() || account.state == "unavailable" {
            view::problem(account)
        } else {
            Some("No extension defines this kind".to_string())
        }
        .or_else(|| failed_check.then(|| "Couldn’t test the connection".to_string()))
        .or_else(|| {
            (testable && view::unhealthy(status)).then(|| health_label(status).to_string())
        });
        let mut item = PageItem::new(format!("account-{}", account.id), account.name.clone()).icon(
            if row.owner.is_some() {
                IconName::Blocks
            } else {
                IconName::KeyRound
            },
        );
        if !summary.is_empty() {
            item = item.summary(summary);
        }
        if account.state == "needs_sign_in" {
            item = item.badge(Badge::new(view::state_label(&account.state)).tone(Tone::Warning));
        }
        if let Some(problem) = problem {
            item = item.problem(problem);
        }
        let signs_in = row.kind.as_ref().is_some_and(|k| k.signs_in());
        if account.state == "needs_sign_in" && signs_in {
            let (weak, account) = (weak.clone(), account.clone());
            item = item.problem_action("Sign in", move |window, cx| {
                weak.update(cx, |this, cx| this.sign_in(&account, window, cx))
                    .ok();
            });
        } else if row.kind.is_some() && (failed_check || account.state == "failed") {
            let (weak, account) = (weak.clone(), account.clone());
            item = item.problem_action("Retry", move |_, cx| {
                weak.update(cx, |this, cx| this.test(&account, cx)).ok();
            });
        }
        if testable {
            item = item.action(self.health_button(account, &weak, cx));
        }
        let delete = {
            let (weak, account) = (weak.clone(), account.clone());
            IconButton::new(
                SharedString::from(format!("delete-{}", account.id)),
                IconName::Trash2,
                "Delete account",
            )
            .tooltip(None)
            .size(ControlSize::Small)
            .on_click(move |_, window, cx| {
                let confirm = Confirm {
                    title: "Delete account?".into(),
                    description: Some(
                        format!(
                            "Delete “{}” and its stored credentials? Extensions that use it need \
                             another account.",
                            account.name
                        )
                        .into(),
                    ),
                    confirm_label: "Delete".into(),
                    destructive: true,
                };
                let params = reference(&account);
                weak.update(cx, |this, cx| {
                    this.confirm(confirm, Method::AccountsDelete, params, window, cx)
                })
                .ok();
            })
        };
        item = item
            .action(self.more_menu(row, has_project, cx))
            .action(delete);
        match &row.owner {
            Some(owner) => {
                let id = owner.id.clone();
                item.on_open(format!("Open {}", owner.name), move |_, cx| {
                    let id = id.clone();
                    weak.update(cx, |_, cx| cx.emit(PageEvent::ShowItem("extensions", id)))
                        .ok();
                })
            }
            None => item,
        }
    }
}

impl SettingsPage for AccountsPage {
    fn blocks(
        &mut self,
        _item: Option<&str>,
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
        if self.accounts.is_none() {
            if self.load_error.is_none() {
                let loading = div()
                    .text_color(cx.theme().colors.text.muted)
                    .child("Loading…");
                blocks.push(("loading", loading.into_any_element()));
            }
            return blocks;
        }
        let project_id = self.project_id(cx);
        let project: Option<SharedString> = project_id
            .as_ref()
            .and_then(|id| self.hub.read(cx).project(id, cx))
            .map(|p| p.name.clone().into());
        let rows = self.rows(cx);
        let searchable = rows.len() >= SEARCH_MIN;
        let query = if searchable {
            self.search.read(cx).text().to_string()
        } else {
            String::new()
        };
        let shown = view::search(&rows, &query, project.as_deref());
        if searchable {
            let count = format!("{} of {}", shown.len(), rows.len());
            blocks.push((
                "search",
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
                            .max_w(rems(20.))
                            .child(SearchField::new(&self.search)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(cx.theme().colors.text.muted)
                            .child(count),
                    )
                    .into_any_element(),
            ));
        }
        if rows.is_empty() {
            let empty = EmptyState::new(
                "No accounts",
                "Add an account from the page of the extension that uses it.",
            )
            .icon(IconName::KeyRound)
            .card();
            blocks.push(("accounts", empty.into_any_element()));
        } else if shown.is_empty() {
            let empty =
                EmptyState::new("No matching accounts", "Try a different search term.").card();
            blocks.push(("accounts", empty.into_any_element()));
        } else {
            // Project accounts first, then User, as on the other lists.
            let levels: &[(&str, Origin)] = &[("project", Origin::Project), ("user", Origin::User)];
            for (level, origin) in levels {
                let items: Vec<PageItem> = shown
                    .iter()
                    .filter(|row| row.account.level == *level)
                    .map(|row| self.row(row, project_id.is_some(), cx))
                    .collect();
                if items.is_empty() {
                    continue;
                }
                let group = OriginGroup::new(origin.clone(), project.clone())
                    .layers(false)
                    .rows(items);
                blocks.push((level, group.into_any_element()));
            }
        }
        blocks
    }

    fn ready(&self, _cx: &App) -> bool {
        self.accounts.is_some()
    }
}
