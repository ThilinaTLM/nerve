//! The notifications the bell and the attention island show: the daemon's
//! activities, the client's own notices and what was read.

use std::collections::{HashMap, HashSet};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use nerve_client::Client;
use nerve_client::contracts::operations::{
    ActivityCancel, ActivityClear, ActivityDeleteConversation, ActivityDismiss, ActivityList,
    ActivityRetry,
};
use nerve_client::contracts::{
    Activity, ActivityCancelParams, ActivityDeleteConversationParams, ActivityListParams,
    ActivityUpdatedNotice, ConversationSummary, UpgradeReport,
};

use super::health::SettingsNotice;
use crate::hub::{Hub, HubEvent};
use crate::notifications::{self, LocalNotice, NotificationItem};

/// How long the list is on screen before its items count as read.
const READ_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

pub struct Inbox {
    hub: Entity<Hub>,
    workbench: Client,
    activities: Vec<Activity>,
    /// Client-side notices, newest last: (serial, notice, time).
    local: Vec<(u64, LocalNotice, i64)>,
    local_serial: u64,
    read_ids: HashSet<String>,
    /// The first daemon snapshot counts as already seen.
    loaded: bool,
    /// The bell's list is on screen.
    open: bool,
    error: Option<String>,
    /// The settings files that do not work.
    settings: SettingsNotice,
    /// Finished storage upgrades the user has not dismissed.
    upgrades: Vec<UpgradeReport>,
    reading: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Inbox {
    pub fn new(hub: Entity<Hub>, workbench: Client, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.subscribe(&hub, |this, _, notice: &LocalNotice, cx| {
                let now = crate::relative_time::now_ms();
                match notifications::duplicate_of(&this.local, notice) {
                    Some(ix) => this.local[ix].2 = now,
                    None => {
                        this.local_serial += 1;
                        this.local.push((this.local_serial, notice.clone(), now));
                    }
                }
                this.changed(cx);
            }),
            cx.subscribe(&hub, |this, _, event, cx| match event {
                HubEvent::WorkbenchConnected => {
                    this.load(cx);
                    this.check_settings(cx);
                    this.load_upgrades(cx);
                }
                HubEvent::WorkbenchNotice { event_type, data }
                    if event_type == "activity.updated" =>
                {
                    match serde_json::from_value::<ActivityUpdatedNotice>(data.clone()) {
                        Ok(notice) => this.apply(notice, cx),
                        Err(e) => tracing::warn!("activity.updated: {e}"),
                    }
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            hub,
            workbench,
            activities: Vec::new(),
            local: Vec::new(),
            local_serial: 0,
            read_ids: HashSet::new(),
            loaded: false,
            open: false,
            error: None,
            settings: SettingsNotice::default(),
            upgrades: Vec::new(),
            reading: None,
            _subscriptions: subscriptions,
        };
        // The workbench channel may already be connected.
        this.load(cx);
        this
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn settings(&self) -> &SettingsNotice {
        &self.settings
    }

    pub fn upgrade_reports(&self) -> &[UpgradeReport] {
        &self.upgrades
    }

    /// On every connect: the daemon may have come back from an upgrade.
    fn load_upgrades(&mut self, cx: &mut Context<Self>) {
        let target = self.hub.read(cx).daemon.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { nerve_client::get_upgrade_reports(&target).await })
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(reports) => {
                    if crate::model::assign(&mut this.upgrades, reports) {
                        cx.notify();
                    }
                }
                Err(e) => tracing::warn!("upgrade reports: {e:#}"),
            });
        })
        .detach();
    }

    /// Dismisses the upgrade notice, on every client. A report leaves it when
    /// the daemon has recorded that.
    pub fn dismiss_upgrades(&mut self, cx: &mut Context<Self>) {
        for report in &self.upgrades {
            let (target, step) = (self.hub.read(cx).daemon.clone(), report.step.to_string());
            cx.spawn(async move |this, cx| {
                let request = step.clone();
                let result = cx
                    .background_spawn(async move {
                        nerve_client::dismiss_upgrade_report(&target, &request).await
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok(()) => this.upgrades.retain(|r| *r.step != *step),
                        Err(e) => this.error = Some(format!("{e:#}")),
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Reads which settings files are invalid.
    pub fn check_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_request(None, cx);
    }

    /// Reloads an invalid settings file, or (the user confirmed) resets it.
    pub fn repair_settings(&mut self, id: String, reset: bool, cx: &mut Context<Self>) {
        self.settings_request(Some((id, reset)), cx);
    }

    fn settings_request(&mut self, repair: Option<(String, bool)>, cx: &mut Context<Self>) {
        if !self.settings.begin() {
            return;
        }
        cx.notify();
        let target = self.hub.read(cx).daemon.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    match repair {
                        Some((id, reset)) => {
                            nerve_client::resolve_settings_health(&target, &id, reset).await
                        }
                        None => nerve_client::get_settings_health(&target).await,
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.settings.finish(result.map_err(|e| e.to_string()));
                cx.notify();
            });
        })
        .detach();
    }

    /// Preview fixtures (`dev/attention_preview.rs`) set the notice directly.
    pub fn show_settings(&mut self, notice: SettingsNotice, cx: &mut Context<Self>) {
        self.settings = notice;
        cx.notify();
    }

    /// Deletes unreadable conversations and their descendants (confirmed).
    pub fn delete_conversations(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<ActivityDeleteConversation>(&ActivityDeleteConversationParams {
                    conversation_ids: ids,
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.error = None;
                        this.load(cx);
                    }
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn activities(&self) -> &[Activity] {
        &self.activities
    }

    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        if open {
            self.error = None;
            self.load(cx);
            self.read_soon(cx);
        } else {
            self.reading = None;
        }
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.read_soon(cx);
        }
        cx.notify();
    }

    /// Unread dots clear shortly after the list has been on screen.
    fn read_soon(&mut self, cx: &mut Context<Self>) {
        self.reading = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(READ_AFTER).await;
            let _ = this.update(cx, |this, cx| {
                let unread: Vec<String> = this
                    .items(cx)
                    .into_iter()
                    .filter(|i| i.unread && !i.is_running())
                    .map(|i| i.id)
                    .collect();
                if !unread.is_empty() {
                    this.read_ids.extend(unread);
                    cx.notify();
                }
            });
        }));
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<ActivityList>(&ActivityListParams(Default::default()))
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(result) => {
                    if !this.loaded {
                        // Work that finished before this session is not news.
                        this.read_ids.extend(
                            result
                                .activities
                                .iter()
                                .filter(|a| !notifications::is_running(a))
                                .map(|a| a.id.clone()),
                        );
                        this.loaded = true;
                    }
                    if this.activities != result.activities {
                        this.activities = result.activities;
                        this.changed(cx);
                    }
                }
                Err(e) => tracing::warn!("activity.list: {e}"),
            });
        })
        .detach();
    }

    fn apply(&mut self, notice: ActivityUpdatedNotice, cx: &mut Context<Self>) {
        let id = notice.activity.id.clone();
        let existing = self.activities.iter().position(|a| a.id == id);
        if notice.removed == Some(true) {
            self.activities.retain(|a| a.id != id);
        } else if let Some(ix) = existing {
            if notice.activity.revision < self.activities[ix].revision {
                return;
            }
            self.activities[ix] = notice.activity;
        } else {
            self.activities.push(notice.activity);
        }
        self.changed(cx);
    }

    /// Everything the list shows, in its order.
    pub fn items(&self, cx: &App) -> Vec<NotificationItem> {
        let hub = self.hub.read(cx);
        let index = hub.index.read(cx);
        let conversations: Vec<&ConversationSummary> = index
            .all_conversations(cx)
            .filter(|c| c.parent_conversation_id.is_none())
            .collect();
        let project_names: HashMap<String, String> = index
            .projects()
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        let unseen: HashSet<String> = index
            .projects()
            .iter()
            .filter_map(|p| index.list(&p.id))
            .flat_map(|list| list.read(cx).unseen().iter().cloned())
            .collect();
        let mut items = notifications::build(&notifications::Input {
            activities: &self.activities,
            conversations: &conversations,
            project_names: &project_names,
            active_project_id: hub.selected_project(cx),
            unseen: &unseen,
            read_ids: &self.read_ids,
        });
        items.extend(self.local.iter().map(|(serial, notice, at)| {
            let id = format!("{}{serial}", notifications::LOCAL_PREFIX);
            notice.item(*serial, *at, !self.read_ids.contains(&id))
        }));
        items.sort_by(|a, b| a.rank().cmp(&b.rank()).then(b.at_ms.cmp(&a.at_ms)));
        items
    }

    /// Stops running work.
    pub fn cancel(&mut self, activity_id: String, cx: &mut Context<Self>) {
        self.act(activity_id, false, cx);
    }

    pub fn retry(&mut self, activity_id: String, cx: &mut Context<Self>) {
        self.act(activity_id, true, cx);
    }

    fn act(&mut self, activity_id: String, retry: bool, cx: &mut Context<Self>) {
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let params = ActivityCancelParams { activity_id };
            let result = if retry {
                workbench
                    .request::<ActivityRetry>(&params)
                    .await
                    .map(|r| (r.accepted, r.reason))
            } else {
                workbench
                    .request::<ActivityCancel>(&params)
                    .await
                    .map(|r| (r.accepted, r.reason))
            };
            let _ = this.update(cx, |this, cx| {
                this.error = match result {
                    Ok((false, reason)) => {
                        Some(reason.unwrap_or_else(|| "Action unavailable.".into()))
                    }
                    Ok(_) => None,
                    Err(e) => Some(e.to_string()),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Takes a settled item off the list.
    pub fn dismiss(&mut self, item: &NotificationItem, cx: &mut Context<Self>) {
        if item.id.starts_with(notifications::LOCAL_PREFIX) {
            self.local.retain(|(serial, ..)| {
                format!("{}{serial}", notifications::LOCAL_PREFIX) != item.id
            });
            cx.notify();
            return;
        }
        if let Some(conversation) = item.conversation_id.clone() {
            // A finished result is dismissed by seeing it.
            self.mark_seen(&conversation, cx);
            return;
        }
        self.dismiss_activity(item.id.clone(), cx);
    }

    pub fn dismiss_activity(&mut self, activity_id: String, cx: &mut Context<Self>) {
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<ActivityDismiss>(&ActivityCancelParams {
                    activity_id: activity_id.clone(),
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.activities.retain(|a| {
                            a.id != activity_id && a.parent_id.as_ref() != Some(&activity_id)
                        });
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn mark_seen(&self, conversation_id: &str, cx: &mut Context<Self>) {
        let index = self.hub.read(cx).index.clone();
        let list = {
            let index = index.read(cx);
            index
                .project_of(conversation_id, cx)
                .and_then(|project| index.list(&project).cloned())
        };
        if let Some(list) = list {
            list.update(cx, |list, cx| list.mark_seen(conversation_id, cx));
        }
    }

    /// Removes every finished item.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        let finished: Vec<String> = self
            .items(cx)
            .into_iter()
            .filter(|i| i.rank() == 2)
            .filter_map(|i| i.conversation_id)
            .collect();
        for conversation in finished {
            self.mark_seen(&conversation, cx);
        }
        self.local.clear();
        cx.notify();
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<ActivityClear>(&ActivityListParams(Default::default()))
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.activities.retain(notifications::is_running);
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
