//! The title bar's notifications bell: needs-attention conversations and the
//! daemon's activities (git, downloads, background jobs, …) in one popover
//! (the web app's `ActivityPopover.svelte`).

use std::collections::{HashMap, HashSet};

use gpui::{
    Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Task, Window, div, prelude::FluentBuilder, px, relative, rems,
};
use nerve_client::contracts::operations::{
    ActivityCancel, ActivityClear, ActivityDismiss, ActivityList, ActivityRetry,
};
use nerve_client::contracts::{
    Activity, ActivityCancelParams, ActivityListParams, ActivityUpdatedNotice,
};
use nerve_ui::prelude::*;

use crate::notifications::{
    self, Action, Child, ChildStatus, Kind, LocalNotice, NotificationItem, Source,
    notification_time,
};
use crate::project_index::ConversationsChanged;
use crate::store::{Store, StoreEvent};

pub struct Notifications {
    store: Entity<Store>,
    activities: Vec<Activity>,
    /// Client-side notices, newest last: (serial, notice, time).
    local: Vec<(u64, LocalNotice, i64)>,
    local_serial: u64,
    read_ids: HashSet<String>,
    /// The first daemon snapshot counts as already seen.
    loaded: bool,
    open: bool,
    error: Option<String>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Notifications {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let index = store.read(cx).index.clone();
        let subscriptions = vec![
            cx.observe(&index, |_, _, cx| cx.notify()),
            cx.subscribe(&index, |_, _, _: &ConversationsChanged, cx| cx.notify()),
            cx.subscribe(&store, |this, _, notice: &LocalNotice, cx| {
                let now = crate::relative_time::now_ms();
                match notifications::duplicate_of(&this.local, notice) {
                    Some(ix) => this.local[ix].2 = now,
                    None => {
                        this.local_serial += 1;
                        this.local.push((this.local_serial, notice.clone(), now));
                    }
                }
                cx.notify();
            }),
            cx.subscribe(&store, |this, _, event, cx| match event {
                StoreEvent::WorkbenchConnected => this.load(cx),
                StoreEvent::WorkbenchNotice { event_type, data }
                    if event_type == "activity.updated" =>
                {
                    match serde_json::from_value::<ActivityUpdatedNotice>(data.clone()) {
                        Ok(notice) => this.apply(notice, cx),
                        Err(e) => log::warn!("activity.updated: {e}"),
                    }
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            store,
            activities: Vec::new(),
            local: Vec::new(),
            local_serial: 0,
            read_ids: HashSet::new(),
            loaded: false,
            open: false,
            error: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            tasks: Vec::new(),
            _subscriptions: subscriptions,
        };
        // The workbench channel may already be connected.
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let workbench = self.store.read(cx).workbench.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<ActivityList>(&ActivityListParams(Default::default()))
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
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
                        this.activities = result.activities;
                        this.error = None;
                    }
                    Err(e) => log::warn!("activity.list: {e}"),
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn apply(&mut self, notice: ActivityUpdatedNotice, cx: &mut Context<Self>) {
        let id = notice.activity.id.clone();
        let existing = self.activities.iter().position(|a| a.id == id);
        if notice.removed == Some(true) {
            self.activities.retain(|a| a.id != id);
        } else if let Some(ix) = existing {
            if notice.activity.revision >= self.activities[ix].revision {
                self.activities[ix] = notice.activity;
            }
        } else {
            self.activities.push(notice.activity);
        }
        if self.open {
            self.mark_visible_read(cx);
        }
        cx.notify();
    }

    fn items(&self, cx: &gpui::App) -> Vec<NotificationItem> {
        let store = self.store.read(cx);
        let conversations: Vec<_> = store
            .index
            .read(cx)
            .all_conversations(cx)
            .filter(|c| c.parent_conversation_id.is_none())
            .collect();
        let project_names: HashMap<String, String> = store
            .index
            .read(cx)
            .projects()
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        let mut items = notifications::build(&notifications::Input {
            activities: &self.activities,
            conversations: &conversations,
            project_names: &project_names,
            active_project_id: store.selected_project(cx),
            read_ids: &self.read_ids,
        });
        items.extend(self.local.iter().map(|(serial, notice, at)| {
            let id = format!("{}{serial}", notifications::LOCAL_PREFIX);
            notice.item(*serial, *at, !self.read_ids.contains(&id))
        }));
        items.sort_by(|a, b| a.rank().cmp(&b.rank()).then(b.at_ms.cmp(&a.at_ms)));
        items
    }

    fn mark_visible_read(&mut self, cx: &gpui::App) {
        let ids: Vec<String> = self
            .items(cx)
            .into_iter()
            .filter(|i| !i.is_running())
            .map(|i| i.id)
            .collect();
        self.read_ids.extend(ids);
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.close(cx);
            return;
        }
        self.open = true;
        self.error = None;
        // Unread dots clear once the user has seen the list.
        self.mark_visible_read(cx);
        window.focus(&self.focus, cx);
        self.load(cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    fn open_conversation(&mut self, id: String, cx: &mut Context<Self>) {
        self.close(cx);
        self.store.update(cx, |s, cx| s.open_agent(id, cx));
    }

    fn cancel(&mut self, activity_id: String, cx: &mut Context<Self>) {
        let workbench = self.store.read(cx).workbench.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<ActivityCancel>(&ActivityCancelParams { activity_id })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.error = match result {
                    Ok(r) if !r.accepted => {
                        Some(r.reason.unwrap_or_else(|| "Action unavailable.".into()))
                    }
                    Ok(_) => None,
                    Err(e) => Some(e.to_string()),
                };
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn retry(&mut self, activity_id: String, cx: &mut Context<Self>) {
        let workbench = self.store.read(cx).workbench.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<ActivityRetry>(&ActivityCancelParams { activity_id })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.error = match result {
                    Ok(r) if !r.accepted => {
                        Some(r.reason.unwrap_or_else(|| "Action unavailable.".into()))
                    }
                    Ok(_) => None,
                    Err(e) => Some(e.to_string()),
                };
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn dismiss(&mut self, item: &NotificationItem, cx: &mut Context<Self>) {
        if item.id.starts_with(notifications::LOCAL_PREFIX) {
            self.local.retain(|(serial, ..)| {
                format!("{}{serial}", notifications::LOCAL_PREFIX) != item.id
            });
            cx.notify();
            return;
        }
        if item.conversation_id.is_some() || !item.is_activity() {
            // A conversation entry has nothing to dismiss on the daemon.
            self.read_ids.insert(item.id.clone());
            cx.notify();
            return;
        }
        let activity_id = item.id.clone();
        let workbench = self.store.read(cx).workbench.clone();
        let task = cx.spawn(async move |this, cx| {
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
        });
        self.tasks.push(task);
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.local.clear();
        let workbench = self.store.read(cx).workbench.clone();
        let task = cx.spawn(async move |this, cx| {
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
        });
        self.tasks.push(task);
    }
}

fn source_icon(source: Source) -> IconName {
    match source {
        Source::Approval => IconName::ShieldAlert,
        Source::Question => IconName::CircleAlert,
        Source::Plan => IconName::ListChecks,
        Source::Configuration => IconName::Settings,
        Source::Conversation => IconName::MessageSquare,
        Source::Git => IconName::GitBranch,
        Source::Download => IconName::Archive,
        Source::Maintenance => IconName::Wrench,
        Source::Files => IconName::File,
        Source::Background => IconName::Terminal,
        Source::Other => IconName::Bell,
    }
}

fn kind_tone(kind: Kind) -> Tone {
    match kind {
        Kind::Attention => Tone::Warning,
        Kind::Running => Tone::Info,
        Kind::Failed => Tone::Destructive,
        Kind::Cancelled => Tone::Neutral,
        Kind::Succeeded => Tone::Success,
    }
}

fn child_row(child: &Child) -> impl IntoElement {
    let (tone, text) = match child.status {
        ChildStatus::Done => (Tone::Success, "done"),
        ChildStatus::Running => (Tone::Info, "running"),
        ChildStatus::Queued => (Tone::Neutral, "queued"),
        ChildStatus::Failed => (Tone::Destructive, "failed"),
    };
    h_flex()
        .gap_1()
        .child(StatusDot::new(tone))
        .child(
            div().flex_1().min_w_0().child(
                Label::new(child.title.clone())
                    .role(TextRole::Caption)
                    .color(TextColor::Muted)
                    .truncate(),
            ),
        )
        .child(
            Label::new(text)
                .role(TextRole::Caption)
                .color(TextColor::Muted),
        )
}

impl Notifications {
    fn row(
        &self,
        ix: usize,
        item: &NotificationItem,
        now_ms: i64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let tone = kind_tone(item.kind);
        let icon = if item.is_running() {
            Spinner::new()
                .size(IconSize::Small)
                .color(tone)
                .into_any_element()
        } else {
            Icon::new(source_icon(item.source))
                .size(IconSize::Small)
                .color(tone)
                .into_any_element()
        };
        let action = item.action.map(|action| {
            let id = item.id.clone();
            let conversation = item.conversation_id.clone();
            let label = match action {
                Action::Open => "Open",
                Action::Stop => "Stop",
                Action::Retry => "Retry",
            };
            Button::new(("notification-action", ix), label)
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Compact)
                .on_click(cx.listener(move |this, _, _, cx| match action {
                    Action::Open => {
                        if let Some(conversation) = conversation.clone() {
                            this.open_conversation(conversation, cx);
                        }
                    }
                    Action::Stop => this.cancel(id.clone(), cx),
                    Action::Retry => this.retry(id.clone(), cx),
                }))
                .into_any_element()
        });
        let dismiss = (!item.is_running()).then(|| {
            let item = item.clone();
            IconButton::new(
                ("notification-dismiss", ix),
                IconName::X,
                SharedString::from(format!("Dismiss {}", item.title)),
            )
            .size(ControlSize::Compact)
            .on_click(cx.listener(move |this, _, _, cx| this.dismiss(&item, cx)))
        });
        let progress = item
            .progress
            .filter(|(_, total)| *total > 0.)
            .map(|(done, total)| {
                div()
                    .h(px(2.))
                    .w_full()
                    .rounded_full()
                    .bg(c.element.hover)
                    .child(
                        div()
                            .h_full()
                            .w(relative((done / total).clamp(0., 1.) as f32))
                            .rounded_full()
                            .bg(c.solid.accent),
                    )
            });
        h_flex()
            .id(("notification", ix))
            .role(Role::ListItem)
            .aria_label(SharedString::from(item.title.clone()))
            .w_full()
            .items_start()
            .gap_2()
            .px_2()
            .py_1p5()
            .child(div().flex_none().mt_0p5().child(icon))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Label::new(item.title.clone())
                                        .weight(gpui::FontWeight::MEDIUM)
                                        .truncate(),
                                ),
                            )
                            .child(
                                Label::new(notification_time(item, now_ms))
                                    .role(TextRole::Caption)
                                    .color(TextColor::Muted),
                            ),
                    )
                    .when(!item.context.is_empty(), |el| {
                        el.child(
                            Label::new(item.context.clone())
                                .role(TextRole::Caption)
                                .color(TextColor::Muted)
                                .truncate(),
                        )
                    })
                    .when_some(item.detail.clone(), |el, detail| {
                        el.child(
                            div()
                                .text_role(TextRole::Caption)
                                .text_color(c.text.muted)
                                .line_clamp(3)
                                .child(detail),
                        )
                    })
                    .children(progress)
                    .when(!item.children.is_empty(), |el| {
                        el.child(
                            v_flex()
                                .gap_0p5()
                                .pl_1()
                                .children(item.children.iter().map(child_row)),
                        )
                    })
                    .children(action.map(|a| h_flex().mt_0p5().child(a))),
            )
            .children(dismiss)
    }

    fn list(&self, items: &[NotificationItem], cx: &mut Context<Self>) -> impl IntoElement {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let sections = [("Needs attention", 0u8), ("Running", 1), ("Finished", 2)];
        let mut body = v_flex().w_full().pb_1();
        let mut ix = 0;
        for (label, rank) in sections {
            let section: Vec<_> = items.iter().filter(|i| i.rank() == rank).collect();
            if section.is_empty() {
                continue;
            }
            body = body.child(
                div()
                    .px_2()
                    .pt_1()
                    .child(GroupLabel::new(label).count(section.len())),
            );
            for item in section {
                body = body.child(self.row(ix, item, now_ms, cx));
                ix += 1;
            }
        }
        body
    }
}

impl Focusable for Notifications {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Notifications {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let items = self.items(cx);
        let attention = items.iter().filter(|i| i.rank() == 0).count();
        let unread = items.iter().filter(|i| i.unread).count();
        let unread_failure = items.iter().any(|i| i.unread && i.kind == Kind::Failed);
        let finished = items.iter().any(|i| i.is_activity() && !i.is_running());

        let (dot, name) = if unread_failure {
            (
                Some(cx.theme().status(Tone::Destructive).fg),
                format!("Notifications, {unread} unread, a failure"),
            )
        } else if attention > 0 {
            (
                Some(cx.theme().status(Tone::Warning).fg),
                format!("Notifications, {attention} need attention"),
            )
        } else if unread > 0 {
            (
                Some(c.solid.accent),
                format!("Notifications, {unread} unread"),
            )
        } else {
            (None, "Notifications".to_string())
        };

        let trigger = div()
            .relative()
            .child(
                IconButton::new(
                    "notifications-bell",
                    IconName::Bell,
                    SharedString::from(name),
                )
                .selected(self.open)
                .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))),
            )
            .children(dot.map(|color| {
                div()
                    .absolute()
                    .top(px(3.))
                    .right(px(3.))
                    .size(px(7.))
                    .rounded_full()
                    .bg(color)
                    .border_1()
                    .border_color(c.surface.chrome)
            }));

        let content =
            self.open.then(|| {
                let body = if items.is_empty() {
                    div()
                        .px_2()
                        .py_4()
                        .flex()
                        .justify_center()
                        .child(
                            Label::new("No notifications")
                                .role(TextRole::Ui)
                                .color(TextColor::Muted),
                        )
                        .into_any_element()
                } else {
                    self.list(&items, cx).into_any_element()
                };
                v_flex()
                    .id("notifications-popover")
                    .role(Role::Dialog)
                    .aria_label("Notifications")
                    .track_focus(&self.focus)
                    .w(rems(22.))
                    .child(
                        h_flex()
                            .h(ControlSize::Medium.height())
                            .px_2()
                            .gap_2()
                            .border_b_1()
                            .border_color(c.border.variant)
                            .child(div().flex_1().child(
                                Label::new("Notifications").weight(gpui::FontWeight::MEDIUM),
                            ))
                            .child(
                                Button::new("notifications-clear", "Clear finished")
                                    .style(ButtonStyle::Ghost)
                                    .size(ControlSize::Compact)
                                    .disabled(!finished)
                                    .on_click(cx.listener(|this, _, _, cx| this.clear(cx))),
                            ),
                    )
                    .children(self.error.clone().map(|error| {
                        div().px_2().py_1().child(
                            Label::new(error)
                                .role(TextRole::Caption)
                                .color(Tone::Destructive),
                        )
                    }))
                    .child(
                        div()
                            .relative()
                            .child(
                                div()
                                    .id("notifications-list")
                                    .role(Role::List)
                                    .aria_label("Notification list")
                                    .max_h(rems(24.))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .child(body),
                            )
                            .child(Scrollbar::new(
                                "notifications-scrollbar",
                                self.scroll.clone(),
                            )),
                    )
            });

        let this = cx.weak_entity();
        Popover::new("notifications-popover-anchor", trigger)
            .placement(PopoverPlacement::BelowEnd)
            .when_some(content, |p, content| p.content(content))
            .on_dismiss(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.close(cx));
            })
    }
}
