//! The footer status bar, after the web app's `StatusBar.svelte`.
//!
//! Left: the left dock toggle, the project directory, the git branch with
//! its changes, running launches, conversations waiting for the user, and
//! fork progress (the web shows forks as toasts; this app has none).
//! Right: subscription usage, layout (zoom and panels), the daemon
//! connection, and the right dock toggle. Each right-hand chip opens a
//! popover.
//!
//! The data the bar needs and nothing else does (usage, daemon status,
//! release, git summaries, launches) lives here, refreshed like the web:
//! usage every 10s and on `usage.subscription.updated`, git on
//! `git.workspace.changed` for the watched project, launches on `launch.*`,
//! the daemon status on each (re)connect, the release check hourly.

mod usage;

use std::time::Duration;

use chrono::{DateTime, Utc};
use gpui::prelude::FluentBuilder;
use gpui::{
    Action, AnyElement, App, AppContext, Context, Entity, Hsla, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Task, WeakEntity, Window, div, px, relative, rems,
};
use nerve_client::contracts::operations::{
    GitWorkspaceSnapshotGet, GitWorkspaceWatchClear, GitWorkspaceWatchSync, LaunchList,
    StatusLatestReleaseGet, UsageSubscriptionGet,
};
use nerve_client::contracts::{
    GitWorkspaceChangedNotice, GitWorkspaceSnapshotGetParams, GitWorkspaceSnapshotGetResult,
    GitWorkspaceSnapshotGetResultSummariesItem as GitRepo, GitWorkspaceWatchClearParams,
    GitWorkspaceWatchSyncParams, StatusLatestReleaseGetParams, StatusResponse,
    UsageSubscriptionGetParams, UsageSubscriptionUpdatedNotice as Usage,
};
use nerve_ui::prelude::*;
use nerve_ui::style::{DEFAULT_REM_SIZE, MAX_REM_SIZE, MIN_REM_SIZE, STATUS_BAR_HEIGHT, radius};
use nerve_ui::window_frame::FrameGeometry;

use self::usage::{MeterTone, provider_label};
use super::dock::DockSide;
use super::workspace::Workspace;
use crate::actions::{FocusComposer, ToggleLeftDock, ToggleRightDock, ZoomIn, ZoomOut, ZoomReset};
use crate::activity::Indicator;
use crate::composer::state::Target;
use crate::projects::tilde_path;
use crate::store::{Store, StoreEvent};
use crate::tabs::TabKey;

/// The web polls subscription usage this often.
const USAGE_POLL: Duration = Duration::from_secs(10);
/// And checks for a newer release this often.
const RELEASE_POLL: Duration = Duration::from_secs(60 * 60);
/// Below this window width (rem) the bar takes the web's phone layout: the
/// project name instead of its path, no branch, the most used quota only,
/// no layout control and the connection dot alone.
const PHONE_WIDTH_REM: f32 = 40.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pop {
    Usage,
    Layout,
    Daemon,
}

/// A launch, as far as the bar cares.
struct LaunchBrief {
    project_id: Option<String>,
    active: bool,
}

pub struct StatusBar {
    store: Entity<Store>,
    workspace: WeakEntity<Workspace>,
    /// The newest snapshot per provider.
    usage: Vec<Usage>,
    usage_task: Option<Task<()>>,
    daemon: Option<StatusResponse>,
    latest_release: Option<String>,
    /// The project whose git summaries this session watches, and its snapshot.
    git_project: Option<String>,
    git: Option<GitWorkspaceSnapshotGetResult>,
    launches: Vec<LaunchBrief>,
    open: Option<Pop>,
    tasks: Vec<Task<()>>,
    git_task: Option<Task<()>>,
    launches_task: Option<Task<()>>,
    _polls: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl StatusBar {
    pub fn new(
        store: Entity<Store>,
        workspace: WeakEntity<Workspace>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe(&store, |this, _, cx| {
                this.sync_git(false, cx);
                cx.notify();
            }),
            cx.subscribe(&store, |this, _, event, cx| match event {
                StoreEvent::Connected => this.load_status(cx),
                StoreEvent::WorkbenchConnected => this.load_workbench(cx),
                StoreEvent::WorkbenchNotice { event_type, data } => {
                    this.notice(event_type, data, cx)
                }
                _ => {}
            }),
        ];
        let poll =
            |every: Duration, f: fn(&mut Self, &mut Context<Self>), cx: &mut Context<Self>| {
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(every).await;
                        if this.update(cx, f).is_err() {
                            break;
                        }
                    }
                })
            };
        let polls = vec![
            poll(USAGE_POLL, Self::load_usage, cx),
            poll(RELEASE_POLL, Self::load_release, cx),
        ];
        let mut this = Self {
            store,
            workspace,
            usage: Vec::new(),
            usage_task: None,
            daemon: None,
            latest_release: None,
            git_project: None,
            git: None,
            launches: Vec::new(),
            open: None,
            tasks: Vec::new(),
            git_task: None,
            launches_task: None,
            _polls: polls,
            _subscriptions: subscriptions,
        };
        // Either channel may already be connected.
        this.load_status(cx);
        this.load_workbench(cx);
        this
    }

    // ---------- data ----------

    fn load_workbench(&mut self, cx: &mut Context<Self>) {
        self.load_usage(cx);
        self.load_launches(cx);
        self.load_release(cx);
        // Watches belong to the workbench session: declare them again.
        self.sync_git(true, cx);
    }

    fn load_status(&mut self, cx: &mut Context<Self>) {
        let target = self.store.read(cx).daemon.clone();
        let fetch = cx.background_spawn(async move { nerve_client::get_status(&target) });
        self.tasks.retain(|t| !t.is_ready());
        self.tasks.push(cx.spawn(async move |this, cx| {
            let result = fetch.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(status) => {
                    this.daemon = Some(status);
                    cx.notify();
                }
                Err(e) => log::warn!("client-config: {e:#}"),
            });
        }));
    }

    /// One request at a time: a slow provider API must not pile up polls.
    fn load_usage(&mut self, cx: &mut Context<Self>) {
        if self.usage_task.as_ref().is_some_and(|t| !t.is_ready()) {
            return;
        }
        let workbench = self.store.read(cx).workbench.clone();
        self.usage_task = Some(cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<UsageSubscriptionGet>(&UsageSubscriptionGetParams(Default::default()))
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(result) => {
                    this.usage = result.usage;
                    cx.notify();
                }
                Err(e) => log::debug!("usage.subscription.get: {e}"),
            });
        }));
    }

    fn load_release(&mut self, cx: &mut Context<Self>) {
        let workbench = self.store.read(cx).workbench.clone();
        self.tasks.retain(|t| !t.is_ready());
        self.tasks.push(cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<StatusLatestReleaseGet>(
                    &StatusLatestReleaseGetParams(Default::default()),
                )
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(release) => {
                    this.latest_release = Some(release.version);
                    cx.notify();
                }
                Err(e) => log::debug!("status.latestRelease.get: {e}"),
            });
        }));
    }

    /// Running launches need only a project and a status, so the records
    /// are read loosely: one odd record must not hide the rest.
    fn load_launches(&mut self, cx: &mut Context<Self>) {
        let workbench = self.store.read(cx).workbench.clone();
        self.launches_task = Some(cx.spawn(async move |this, cx| {
            let result = workbench
                .request_json::<LaunchList>(serde_json::json!({}))
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(result) => {
                    this.launches = result["launches"]
                        .as_array()
                        .map(|launches| launches.iter().map(launch_brief).collect())
                        .unwrap_or_default();
                    cx.notify();
                }
                Err(e) => log::debug!("launch.list: {e}"),
            });
        }));
    }

    /// Keeps the selected project's git summaries live (the web's
    /// `holdGitWorkspace({ visible: true })` for the active project).
    fn sync_git(&mut self, force: bool, cx: &mut Context<Self>) {
        let project = self.store.read(cx).selected_project.clone();
        if project == self.git_project && !force {
            return;
        }
        let previous = std::mem::replace(&mut self.git_project, project.clone());
        if previous != project {
            self.git = None;
        }
        let workbench = self.store.read(cx).workbench.clone();
        self.git_task = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous.filter(|p| Some(p) != project.as_ref()) {
                let params = GitWorkspaceWatchClearParams {
                    project_id: previous,
                };
                let _ = workbench.request::<GitWorkspaceWatchClear>(&params).await;
            }
            let Some(project_id) = project else {
                return;
            };
            let params = GitWorkspaceWatchSyncParams {
                project_id: project_id.clone(),
                visible: true,
                detail: Vec::new(),
                hint: None,
            };
            if let Err(e) = workbench.request::<GitWorkspaceWatchSync>(&params).await {
                log::debug!("git.workspace.watch.sync: {e}");
            }
            let snapshot = workbench
                .request::<GitWorkspaceSnapshotGet>(&GitWorkspaceSnapshotGetParams { project_id })
                .await;
            let _ = this.update(cx, |this, cx| this.apply_git(snapshot, cx));
        }));
    }

    fn read_git(&mut self, cx: &mut Context<Self>) {
        let Some(project_id) = self.git_project.clone() else {
            return;
        };
        let workbench = self.store.read(cx).workbench.clone();
        self.git_task = Some(cx.spawn(async move |this, cx| {
            let snapshot = workbench
                .request::<GitWorkspaceSnapshotGet>(&GitWorkspaceSnapshotGetParams { project_id })
                .await;
            let _ = this.update(cx, |this, cx| this.apply_git(snapshot, cx));
        }));
    }

    fn apply_git(
        &mut self,
        snapshot: Result<GitWorkspaceSnapshotGetResult, nerve_client::ClientError>,
        cx: &mut Context<Self>,
    ) {
        match snapshot {
            Ok(snapshot) if Some(&snapshot.project_id) == self.git_project.as_ref() => {
                self.git = Some(snapshot);
                cx.notify();
            }
            Ok(_) => {}
            Err(e) => log::debug!("git.workspace.snapshot.get: {e}"),
        }
    }

    fn notice(&mut self, event_type: &str, data: &serde_json::Value, cx: &mut Context<Self>) {
        match event_type {
            "usage.subscription.updated" => match serde_json::from_value::<Usage>(data.clone()) {
                Ok(update) => {
                    self.usage.retain(|u| u.provider != update.provider);
                    self.usage.push(update);
                    cx.notify();
                }
                Err(e) => log::warn!("usage.subscription.updated: {e}"),
            },
            "git.workspace.changed" => {
                let Ok(change) = serde_json::from_value::<GitWorkspaceChangedNotice>(data.clone())
                else {
                    return;
                };
                if Some(&change.project_id) != self.git_project.as_ref() {
                    return;
                }
                let held = self.git.as_ref();
                let stale = held.is_none_or(|g| !g.loaded || g.revision < change.revision);
                if stale && (!change.repos.is_empty() || held.is_none_or(|g| !g.loaded)) {
                    self.read_git(cx);
                }
            }
            "launch.output" => {}
            t if t.starts_with("launch.") => self.load_launches(cx),
            _ => {}
        }
    }

    fn toggle(&mut self, pop: Pop, cx: &mut Context<Self>) {
        self.open = (self.open != Some(pop)).then_some(pop);
        cx.notify();
    }

    fn dismiss(&self, cx: &mut Context<Self>) -> impl Fn(&mut Window, &mut App) + 'static {
        let this = cx.entity().downgrade();
        move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                this.open = None;
                cx.notify();
            });
        }
    }

    /// The provider of the active composer's model, which the usage chip
    /// follows (the web's `selectedProvider`).
    fn selected_provider(&self, cx: &App) -> Option<String> {
        let workspace = self.workspace.upgrade()?;
        let store = self.store.read(cx);
        let target = match store.tabs.active()? {
            TabKey::Conversation(id) => Target::Conversation(id.clone()),
            TabKey::Draft(id) => {
                let draft = store.tabs.draft(id)?;
                Target::Draft {
                    id: draft.id.clone(),
                    project_id: draft.project_id.clone(),
                }
            }
            TabKey::Diagram(_) => return None,
        };
        let state = workspace.read(cx).composer.read(cx).state().clone();
        let model = state.read(cx).view(&target)?.resolution.model()?;
        Some(model.provider)
    }

    // ---------- left ----------

    fn project_chip(&self, phone: bool, cx: &App) -> Option<AnyElement> {
        let store = self.store.read(cx);
        let project = store
            .selected_project
            .as_ref()
            .and_then(|id| store.project(id));
        let (label, title) = match project {
            Some(p) if phone => (p.name.clone(), p.directory.clone()),
            Some(p) => {
                // The daemon's home, as the web: the daemon may run as
                // another user or on another machine.
                let home = self
                    .daemon
                    .as_ref()
                    .map(|d| d.storage.user_home.as_str())
                    .or(store.home.as_deref());
                (tilde_path(&p.directory, home), p.directory.clone())
            }
            None => ("No project".to_string(), String::new()),
        };
        Some(
            chip("status-project")
                .min_w_0()
                .flex_shrink(1.)
                .when(!title.is_empty(), |el| el.tooltip(Tooltip::text(title)))
                .child(Label::new(label).color(TextColor::Muted).truncate())
                .into_any_element(),
        )
    }

    fn git_chip(&self) -> Option<AnyElement> {
        let snapshot = self.git.as_ref()?;
        let repo = snapshot.summaries.first()?;
        let branch = repo
            .current_branch
            .clone()
            .unwrap_or_else(|| "detached".to_string());
        let count = |icon: IconName, n: u64, name: String| {
            h_flex()
                .id(SharedString::from(format!("status-git-{icon:?}")))
                .flex_none()
                .gap_0p5()
                .aria_label(name)
                .child(
                    Icon::new(icon)
                        .size(IconSize::XSmall)
                        .color(TextColor::Muted),
                )
                .child(n.to_string())
        };
        let ahead = repo.ahead.unwrap_or(0).max(0) as u64;
        let behind = repo.behind.unwrap_or(0).max(0) as u64;
        Some(
            chip("status-git")
                .min_w_0()
                .flex_shrink(1.)
                .gap_2()
                .tooltip(Tooltip::text(git_title(repo, snapshot.summaries.len())))
                .child(
                    Icon::new(IconName::GitBranch)
                        .size(IconSize::XSmall)
                        .color(TextColor::Muted),
                )
                .child(Label::new(branch).color(TextColor::Muted).truncate())
                .when(repo.change_count > 0, |el| {
                    el.child(count(
                        IconName::Diff,
                        repo.change_count,
                        change_count_label(repo.change_count),
                    ))
                })
                .when(repo.change_count == 0 && repo.dirty, |el| {
                    el.child(
                        div()
                            .id("status-git-dirty")
                            .aria_label("Uncommitted changes")
                            .child("•"),
                    )
                })
                .when(ahead > 0, |el| {
                    el.child(count(IconName::ArrowUp, ahead, format!("{ahead} ahead")))
                })
                .when(behind > 0, |el| {
                    el.child(count(
                        IconName::ArrowDown,
                        behind,
                        format!("{behind} behind"),
                    ))
                })
                .into_any_element(),
        )
    }

    fn launches_chip(&self, cx: &App) -> Option<AnyElement> {
        let project = self.store.read(cx).selected_project.clone()?;
        let active = self
            .launches
            .iter()
            .filter(|l| l.active && l.project_id.as_deref() == Some(project.as_str()))
            .count();
        (active > 0).then(|| {
            let noun = if active == 1 { "launch" } else { "launches" };
            chip("status-launches")
                .tooltip(Tooltip::text(format!("{active} running {noun}")))
                .child(
                    Icon::new(IconName::Terminal)
                        .size(IconSize::XSmall)
                        .color(TextColor::Muted),
                )
                .child(active.to_string())
                .into_any_element()
        })
    }

    /// Conversations of this project waiting for the user; opens the first.
    fn approvals_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let store = self.store.read(cx);
        let project = store.selected_project.as_ref()?;
        let waiting: Vec<&str> = store
            .conversations
            .get(project)?
            .iter()
            .filter(|c| Indicator::of(c) == Indicator::NeedsUser)
            .map(|c| c.id.as_str())
            .collect();
        let first = waiting.first()?.to_string();
        let n = waiting.len();
        let noun = if n == 1 {
            "pending approval"
        } else {
            "pending approvals"
        };
        let warning = cx.theme().colors.warning.fg;
        Some(
            div()
                .id("status-approvals-tip")
                .flex_none()
                .tooltip(Tooltip::text(format!("{n} {noun} · Open conversation")))
                .child(
                    ButtonLike::new("status-approvals", format!("Open {noun}"))
                        .size(ControlSize::Compact)
                        .child(
                            h_flex()
                                .gap_1p5()
                                .text_color(warning)
                                .child(
                                    Icon::new(IconName::TriangleAlert)
                                        .size(IconSize::XSmall)
                                        .color(TextColor::Status(Tone::Warning)),
                                )
                                .child(n.to_string()),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let id = first.clone();
                            this.store.update(cx, |s, cx| s.open_conversation(id, cx));
                            window.dispatch_action(FocusComposer.boxed_clone(), cx);
                        })),
                )
                .into_any_element(),
        )
    }

    /// Forks in flight, then a fork that finished while its source was out
    /// of view, offered to open.
    fn fork_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let store = self.store.read(cx);
        if !store.forking.is_empty() {
            return Some(
                h_flex()
                    .id("status-forking")
                    .role(Role::Status)
                    .flex_none()
                    .gap_1()
                    .px_1p5()
                    .child(Spinner::new().size(IconSize::XSmall).color(Tone::Info))
                    .child(
                        Label::new("Forking conversation…")
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    )
                    .into_any_element(),
            );
        }
        let (_, title) = store.forked.as_ref()?;
        let label = format!("Forked to «{title}»");
        Some(
            Button::new("status-forked", label)
                .icon(IconName::GitFork)
                .size(ControlSize::Compact)
                .style(ButtonStyle::Tinted(Tone::Success))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.store.update(cx, |s, cx| s.open_forked(cx));
                    window.dispatch_action(FocusComposer.boxed_clone(), cx);
                }))
                .into_any_element(),
        )
    }

    // ---------- right ----------

    fn usage_popover(&self, phone: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected = self.selected_provider(cx);
        let entries = usage::entries(
            |p| self.usage.iter().find(|u| u.provider == p),
            selected.as_deref(),
        );
        let entry = usage::trigger_entry(&entries)?;
        let now = Utc::now();
        let c = cx.theme().colors.clone();
        let meters = usage::trigger_meters(entry.usage, phone);
        let consumption = meters
            .is_empty()
            .then(|| usage::consumption_quotas(entry.usage).into_iter().next())
            .flatten();
        let reset = (!phone)
            .then(|| {
                meters
                    .first()
                    .and_then(|m| usage::reset_short(m.quota, now))
            })
            .flatten();
        let open = self.open == Some(Pop::Usage);
        let mut content = h_flex()
            .gap_1p5()
            .whitespace_nowrap()
            .child(provider_label(entry.provider));
        if let Some(quota) = consumption {
            let exhausted = quota.exhausted == Some(true);
            content = content.child(
                div()
                    .when(exhausted, |el| el.text_color(c.destructive.fg))
                    .child(usage::consumption_chip_value(quota)),
            );
        } else if meters.is_empty() {
            content = content.child(
                div()
                    .id("status-usage-none")
                    .aria_label("No data")
                    .child("—"),
            );
        }
        for meter in &meters {
            let tone = usage::meter_tone(meter.quota);
            let percent = meter.quota.used_percent.unwrap_or(0.).clamp(0., 100.) as f32;
            content = content.child(
                h_flex()
                    .gap_1()
                    .children(meter.abbreviation.clone())
                    .child(
                        div()
                            .w(rems(1.5))
                            .h(px(4.))
                            .rounded_full()
                            .overflow_hidden()
                            .bg(c.border.default)
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(meter_color(tone, &c))
                                    .w(relative(percent / 100.)),
                            ),
                    )
                    .child(
                        div()
                            .when(tone != MeterTone::Success, |el| {
                                el.text_color(meter_color(tone, &c))
                            })
                            .child(usage::percent_label(meter.quota.used_percent)),
                    ),
            );
        }
        let title = usage::chip_title(&entries);
        let trigger = div()
            .id("status-usage-tip")
            .flex_none()
            .when(!open, |el| el.tooltip(Tooltip::text(title)))
            .child(
                ButtonLike::new("status-usage", "Open subscription usage details")
                    .size(ControlSize::Compact)
                    .muted()
                    .expanded(open)
                    .selected(open)
                    .child(content.children(reset))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(Pop::Usage, cx))),
            );
        let panel = open.then(|| {
            let updated = usage::last_updated(&entries);
            let sections = entries.iter().enumerate().map(|(ix, entry)| {
                let label = match entry.usage.and_then(|u| u.plan_type.as_deref()) {
                    Some(plan) => format!("{} · {plan}", provider_label(entry.provider)),
                    None => provider_label(entry.provider).to_string(),
                };
                let badge = entry
                    .active
                    .then(|| Badge::new("Active").into_any_element());
                section(Some(label), badge, ix > 0, &c)
                    .children(quota_list(entry.usage, now, &c))
                    .into_any_element()
            });
            panel(rems(20.))
                .child(header(
                    "Subscription usage",
                    updated.map(|t| format!("Updated {t}")),
                ))
                .child(body().children(sections))
        });
        Some(
            Popover::new("status-usage-popover", trigger)
                .placement(PopoverPlacement::AboveEnd)
                .arrow(true)
                .when_some(panel, |p, panel| p.content(panel))
                .on_dismiss(self.dismiss(cx))
                .into_any_element(),
        )
    }

    fn layout_popover(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let rem = f32::from(window.rem_size());
        let percent = zoom_percent(rem);
        let level = zoom_level_label(rem);
        let open = self.open == Some(Pop::Layout);
        let trigger = div()
            .id("status-layout-tip")
            .flex_none()
            .when(!open, |el| {
                el.tooltip(Tooltip::text(format!("Layout · Zoom {percent}%")))
            })
            .child(
                ButtonLike::new("status-layout", "Open layout controls")
                    .size(ControlSize::Compact)
                    .muted()
                    .expanded(open)
                    .selected(open)
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(Icon::new(IconName::PanelsTopLeft).size(IconSize::XSmall))
                            .child(format!("{percent}%")),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(Pop::Layout, cx))),
            );
        let panel = open.then(|| {
            let c = cx.theme().colors.clone();
            let zoom = |id: &'static str,
                        icon,
                        name: &'static str,
                        disabled: bool,
                        action: Box<dyn Action>| {
                div()
                    .id(SharedString::from(format!("{id}-tip")))
                    .tooltip(Tooltip::text(name))
                    .child(IconButton::new(id, icon, name).disabled(disabled).on_click(
                        move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx),
                    ))
            };
            let docks = [
                (
                    DockSide::Left,
                    IconName::PanelLeft,
                    "Left Panel",
                    ToggleLeftDock.boxed_clone(),
                    shortcut(false),
                ),
                (
                    DockSide::Right,
                    IconName::PanelRight,
                    "Right Panel",
                    ToggleRightDock.boxed_clone(),
                    shortcut(true),
                ),
            ];
            let rows = docks.into_iter().map(|(side, icon, label, action, keys)| {
                let open = self.dock_open(side, cx);
                ButtonLike::new(SharedString::from(format!("status-dock-{label}")), label)
                    .size(ControlSize::Medium)
                    .full_width()
                    .selected(open)
                    .toggled(open)
                    .child(
                        Icon::new(icon)
                            .size(IconSize::Large)
                            .color(TextColor::Muted),
                    )
                    .child(div().flex_1().ml_1().child(label))
                    .child(kbd(keys, &c))
                    .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
            });
            panel(rems(16.))
                .child(header("Layout", Some(format!("Zoom {percent}%"))))
                .child(
                    body()
                        .child(
                            h_flex()
                                .px_1p5()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .id("status-zoom")
                                        .gap_1()
                                        .aria_label("Zoom controls")
                                        .child(zoom(
                                            "status-zoom-out",
                                            IconName::ZoomOut,
                                            "Zoom out",
                                            rem <= MIN_REM_SIZE,
                                            ZoomOut.boxed_clone(),
                                        ))
                                        .child(zoom(
                                            "status-zoom-reset",
                                            IconName::RotateCcw,
                                            "Reset zoom",
                                            rem == DEFAULT_REM_SIZE,
                                            ZoomReset.boxed_clone(),
                                        ))
                                        .child(zoom(
                                            "status-zoom-in",
                                            IconName::ZoomIn,
                                            "Zoom in",
                                            rem >= MAX_REM_SIZE,
                                            ZoomIn.boxed_clone(),
                                        )),
                                )
                                .child(
                                    Label::new(format!("Zoom level {level}"))
                                        .color(TextColor::Muted),
                                ),
                        )
                        .child(section(Some("Panels".into()), None, true, &c).children(rows)),
                )
        });
        Popover::new("status-layout-popover", trigger)
            .placement(PopoverPlacement::AboveEnd)
            .arrow(true)
            .when_some(panel, |p, panel| p.content(panel))
            .on_dismiss(self.dismiss(cx))
            .into_any_element()
    }

    fn daemon_popover(&self, phone: bool, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.read(cx);
        let health = store.health();
        let (tone, summary) = (health.tone(), health.summary());
        let owned = store.owns_daemon();
        let daemon_home = store.daemon.home.clone();
        let open = self.open == Some(Pop::Daemon);
        let trigger = div()
            .id("status-daemon-tip")
            .flex_none()
            .when(!open, |el| {
                el.tooltip(Tooltip::text(format!("Nerve daemon · {summary}")))
            })
            .child(
                ButtonLike::new("status-daemon", "Open daemon status")
                    .size(ControlSize::Compact)
                    .muted()
                    .expanded(open)
                    .selected(open)
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(StatusDot::new(tone))
                            .when(!phone, |el| el.child(summary)),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(Pop::Daemon, cx))),
            );
        let panel = open.then(|| {
            let status = self.daemon.as_ref();
            let (version, outdated) = status
                .map(|s| version_label(&s.version, self.latest_release.as_deref()))
                .unzip();
            let uptime = status
                .and_then(|s| DateTime::parse_from_rfc3339(&s.started_at).ok())
                .and_then(|t| {
                    let minutes = (Utc::now() - t.with_timezone(&Utc)).num_seconds() as f64 / 60.;
                    usage::format_duration_minutes(minutes)
                });
            let index = status.map(|s| {
                if s.storage.index_healthy {
                    ("Healthy", Tone::Success)
                } else {
                    ("Rebuilding", Tone::Warning)
                }
            });
            let home = status.map(|s| s.storage.home.clone());
            panel(rems(16.))
                .child(header("Nerve daemon", None))
                .child(
                    body().child(
                        v_flex()
                            .px_1p5()
                            .py_0p5()
                            .gap_1()
                            .child(property(
                                "Version",
                                version,
                                outdated.filter(|o| *o).map(|_| Tone::Warning),
                                false,
                            ))
                            .child(property("Uptime", uptime, None, false))
                            .child(property(
                                "Index",
                                index.map(|(l, _)| l.to_string()),
                                index.map(|(_, t)| t),
                                false,
                            ))
                            .child(
                                div()
                                    .id("status-data-dir")
                                    .when_some(home.clone(), |el, home| {
                                        el.tooltip(Tooltip::text(home))
                                    })
                                    .child(property("Data dir", home, None, true)),
                            ),
                    ),
                )
                .child(self.daemon_actions(owned, daemon_home.clone(), cx))
        });
        Popover::new("status-daemon-popover", trigger)
            .placement(PopoverPlacement::AboveEnd)
            .arrow(true)
            .when_some(panel, |p, panel| p.content(panel))
            .on_dismiss(self.dismiss(cx))
            .into_any_element()
    }

    /// Restart (a daemon this app started), logs and crash reports.
    fn daemon_actions(
        &self,
        owned: bool,
        home: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let logs = home.join("logs");
        let crashes = home.join("crashes");
        let has_crashes = crashes.is_dir();
        h_flex()
            .px_1p5()
            .pt_1()
            .gap_1()
            .flex_wrap()
            .when(owned, |el| {
                el.child(
                    Button::new("status-daemon-restart", "Restart")
                        .icon(IconName::RotateCcw)
                        .size(ControlSize::Compact)
                        .style(ButtonStyle::Outlined)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open = None;
                            this.store.update(cx, |s, _| s.restart_daemon());
                            cx.notify();
                        })),
                )
            })
            .child(
                Button::new("status-daemon-logs", "Logs")
                    .size(ControlSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, _, cx| cx.open_with_system(&logs)),
            )
            .when(has_crashes, |el| {
                el.child(
                    Button::new("status-daemon-crashes", "Crash reports")
                        .size(ControlSize::Compact)
                        .style(ButtonStyle::Outlined)
                        .on_click(move |_, _, cx| cx.open_with_system(&crashes)),
                )
            })
    }

    fn dock_open(&self, side: DockSide, cx: &App) -> bool {
        self.workspace
            .upgrade()
            .is_some_and(|w| w.read(cx).dock_open(side))
    }

    fn dock_toggle(&self, side: DockSide, cx: &App) -> AnyElement {
        let open = self.dock_open(side, cx);
        let (icon, word, action, id): (_, _, Box<dyn Action>, _) = match (side, open) {
            (DockSide::Left, true) => (
                IconName::PanelLeftClose,
                "left",
                ToggleLeftDock.boxed_clone(),
                "toggle-left",
            ),
            (DockSide::Left, false) => (
                IconName::PanelLeft,
                "left",
                ToggleLeftDock.boxed_clone(),
                "toggle-left",
            ),
            (DockSide::Right, true) => (
                IconName::PanelRightClose,
                "right",
                ToggleRightDock.boxed_clone(),
                "toggle-right",
            ),
            (DockSide::Right, false) => (
                IconName::PanelRight,
                "right",
                ToggleRightDock.boxed_clone(),
                "toggle-right",
            ),
        };
        let verb = if open { "Hide" } else { "Show" };
        div()
            .id(SharedString::from(format!("{id}-tip")))
            .flex_none()
            .tooltip(Tooltip::text(format!("{verb} {word} panel")))
            .child(
                IconButton::new(id, icon, format!("Toggle {word} panel"))
                    .size(ControlSize::Compact)
                    .on_click(move |_, window, cx| {
                        window.dispatch_action(action.boxed_clone(), cx)
                    }),
            )
            .into_any_element()
    }
}

impl Render for StatusBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let corners = FrameGeometry::of(window).content_radius();
        let phone = f32::from(window.viewport_size().width) / f32::from(window.rem_size())
            < PHONE_WIDTH_REM;
        let left = h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap_0p5()
            .child(self.dock_toggle(DockSide::Left, cx))
            .children(self.project_chip(phone, cx))
            .when(!phone, |el| el.children(self.git_chip()))
            .children(self.launches_chip(cx))
            .children(self.approvals_chip(cx))
            .children(self.fork_status(cx));
        let right = h_flex()
            .flex_none()
            .gap_0p5()
            .children(self.usage_popover(phone, cx))
            .when(!phone, |el| el.child(self.layout_popover(window, cx)))
            .child(self.daemon_popover(phone, cx))
            .child(self.dock_toggle(DockSide::Right, cx));
        h_flex()
            .id("status-bar")
            .role(Role::Status)
            .aria_label("Status bar")
            .flex_none()
            .h(STATUS_BAR_HEIGHT)
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
            .px_1p5()
            .gap_2()
            .justify_between()
            .bg(c.surface.chrome)
            .border_t_1()
            .border_color(c.border.default)
            .text_role(TextRole::Caption)
            .text_color(c.text.muted)
            .child(left)
            .child(right)
    }
}

// ---------- pieces ----------

/// A status bar item: one shape for text and controls (the web's `STATUS_BAR_CHIP`).
fn chip(id: &'static str) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id(id)
        .flex_none()
        .h(ControlSize::Compact.height())
        .px_1p5()
        .gap_1p5()
        .rounded(radius::SM)
        .whitespace_nowrap()
}

fn launch_brief(launch: &serde_json::Value) -> LaunchBrief {
    LaunchBrief {
        project_id: launch["projectId"].as_str().map(str::to_string),
        active: matches!(
            launch["status"].as_str(),
            Some("starting" | "running" | "ready" | "stopping")
        ),
    }
}

fn change_count_label(n: u64) -> String {
    format!("{n} {}", if n == 1 { "change" } else { "changes" })
}

/// The git chip's tooltip ("Branch: main • 3 changes • 1 ahead").
fn git_title(repo: &GitRepo, repo_count: usize) -> String {
    let mut details = vec![if repo.detached {
        "Detached HEAD".to_string()
    } else {
        format!(
            "Branch: {}",
            repo.current_branch.as_deref().unwrap_or("detached")
        )
    }];
    if repo_count > 1 {
        let name = if repo.relative_path == "." {
            &repo.name
        } else {
            &repo.relative_path
        };
        details.insert(0, format!("Repo: {name}"));
    }
    if repo.change_count > 0 {
        details.push(change_count_label(repo.change_count));
    }
    if let Some(n) = repo.ahead.filter(|n| *n > 0) {
        details.push(format!("{n} ahead"));
    }
    if let Some(n) = repo.behind.filter(|n| *n > 0) {
        details.push(format!("{n} behind"));
    }
    if !repo.has_upstream && !repo.detached {
        details.push("No upstream".to_string());
    }
    details.join(" • ")
}

fn meter_color(tone: MeterTone, c: &nerve_ui::theme::Colors) -> Hsla {
    match tone {
        MeterTone::Success => c.success.fg,
        MeterTone::Warning => c.warning.fg,
        MeterTone::Destructive => c.destructive.fg,
    }
}

/// UI size as the web's zoom percentage.
pub(super) fn zoom_percent(rem: f32) -> u32 {
    (rem / DEFAULT_REM_SIZE * 100.).round() as u32
}

/// Zoom steps from the default size ("0", "+2", "-1").
pub(super) fn zoom_level_label(rem: f32) -> String {
    let level = (rem - DEFAULT_REM_SIZE).round() as i32;
    if level > 0 {
        format!("+{level}")
    } else {
        level.to_string()
    }
}

/// A dock toggle's key binding, as the web formats it.
fn shortcut(right: bool) -> &'static str {
    match (cfg!(target_os = "macos"), right) {
        (true, false) => "⌘B",
        (true, true) => "⌥⌘B",
        (false, false) => "Ctrl+B",
        (false, true) => "Ctrl+Alt+B",
    }
}

/// "v0.44.2", plus "· v0.45.0 available" when a newer stable release exists.
pub(super) fn version_label(version: &str, latest: Option<&str>) -> (String, bool) {
    let display = |v: &str| format!("v{}", v.trim_start_matches('v'));
    match latest.filter(|l| version_outdated(version, l)) {
        Some(latest) => (
            format!("{} · {} available", display(version), display(latest)),
            true,
        ),
        None => (display(version), false),
    }
}

/// `current` is an older semantic version than `latest` (prereleases sort
/// before their release).
pub(super) fn version_outdated(current: &str, latest: &str) -> bool {
    fn parse(v: &str) -> Option<([u64; 3], Vec<String>)> {
        let v = v.trim().trim_start_matches('v');
        let v = v.split('+').next()?;
        let (core, pre) = match v.split_once('-') {
            Some((core, pre)) => (core, pre.split('.').map(str::to_string).collect()),
            None => (v, Vec::new()),
        };
        let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
        let numbers = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some((numbers, pre))
    }
    let (Some((a, a_pre)), Some((b, b_pre))) = (parse(current), parse(latest)) else {
        return false;
    };
    if a != b {
        return a < b;
    }
    match (a_pre.is_empty(), b_pre.is_empty()) {
        (true, true) | (true, false) => false,
        (false, true) => true,
        (false, false) => {
            for (x, y) in a_pre.iter().zip(&b_pre) {
                if x == y {
                    continue;
                }
                return match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x < y,
                    (Ok(_), Err(_)) => true,
                    (Err(_), Ok(_)) => false,
                    _ => x < y,
                };
            }
            a_pre.len() < b_pre.len()
        }
    }
}

// Popover panel parts (ui-kit's `popover-panel`): header, body, sections,
// meters and properties.

fn panel(width: gpui::Rems) -> gpui::Div {
    v_flex().w(width).text_role(TextRole::Ui)
}

fn header(title: &'static str, meta: Option<String>) -> PanelHeader {
    PanelHeader::new(title)
        .popover()
        .when_some(meta, |h, meta| h.count(meta))
}

fn body() -> gpui::Div {
    v_flex().gap_2().px_2().pb_2()
}

/// A group in a panel: a muted label with an optional trailing action
/// (a badge), and a hairline above it when it follows another group.
fn section(
    label: Option<String>,
    action: Option<AnyElement>,
    separated: bool,
    c: &nerve_ui::theme::Colors,
) -> gpui::Div {
    v_flex()
        .gap_1()
        .when(separated, |el| {
            el.border_t_1().border_color(c.border.variant).pt_2()
        })
        .when(label.is_some() || action.is_some(), |el| {
            el.child(
                GroupLabel::new(label.unwrap_or_default())
                    .dense()
                    .when_some(action, |g, action| g.trailing(action)),
            )
        })
}

fn meter(
    label: String,
    value: String,
    percent: Option<f64>,
    tone: MeterTone,
    caption: Option<String>,
    c: &nerve_ui::theme::Colors,
) -> gpui::Div {
    let fraction = (percent.unwrap_or(0.).clamp(0., 100.) / 100.) as f32;
    v_flex()
        .gap_1()
        .px_1p5()
        .py_0p5()
        .child(
            h_flex()
                .justify_between()
                .gap_4()
                .child(Label::new(label).color(TextColor::Muted).truncate())
                .child(div().flex_none().child(value)),
        )
        .child(
            div()
                .h(px(4.))
                .rounded_full()
                .overflow_hidden()
                .bg(c.text.default.opacity(0.12))
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(meter_color(tone, c))
                        .w(relative(fraction)),
                ),
        )
        .children(caption.map(|t| Label::new(t).color(TextColor::Muted)))
}

/// One provider's quotas: meters, uncapped consumption, then unlimited items.
fn quota_list(
    usage: Option<&Usage>,
    now: DateTime<Utc>,
    c: &nerve_ui::theme::Colors,
) -> Vec<AnyElement> {
    let mut rows: Vec<AnyElement> = usage::quota_meters(usage)
        .into_iter()
        .map(|m| {
            meter(
                m.label.clone(),
                usage::meter_value(m.quota),
                m.quota.used_percent,
                usage::meter_tone(m.quota),
                usage::quota_caption(m.quota, now),
                c,
            )
            .into_any_element()
        })
        .collect();
    for quota in usage::consumption_quotas(usage) {
        let tone = (quota.exhausted == Some(true)).then_some(Tone::Destructive);
        rows.push(
            div()
                .px_1p5()
                .py_0p5()
                .child(property(
                    &quota.label,
                    Some(usage::consumption_value(quota)),
                    tone,
                    false,
                ))
                .into_any_element(),
        );
        if let Some(caption) = usage::quota_caption(quota, now) {
            rows.push(muted_line(caption));
        }
    }
    if let Some(summary) = usage::unlimited_summary(usage) {
        rows.push(muted_line(summary));
    }
    if rows.is_empty() {
        rows.push(muted_line("No data".to_string()));
    }
    rows
}

fn muted_line(text: String) -> AnyElement {
    div()
        .px_1p5()
        .child(Label::new(text).color(TextColor::Muted))
        .into_any_element()
}

/// A label and its value on one line; the value truncates.
fn property(label: &str, value: Option<String>, tone: Option<Tone>, mono: bool) -> gpui::Div {
    let value = Label::new(value.unwrap_or_else(|| "—".to_string()))
        .color(tone.map_or(TextColor::Default, TextColor::Status))
        .truncate();
    h_flex()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex_none()
                .child(Label::new(label.to_string()).color(TextColor::Muted)),
        )
        .child(
            div()
                .min_w_0()
                .flex_shrink(1.)
                .child(if mono { value.mono() } else { value }),
        )
}

/// A key binding in a bordered cap.
fn kbd(keys: &'static str, c: &nerve_ui::theme::Colors) -> gpui::Div {
    div()
        .flex_none()
        .px_1()
        .rounded(radius::SM)
        .border_1()
        .border_color(c.border.default)
        .text_role(TextRole::Caption)
        .text_color(c.text.muted)
        .child(keys)
}

#[cfg(test)]
#[path = "tests/status_bar.rs"]
mod tests;
