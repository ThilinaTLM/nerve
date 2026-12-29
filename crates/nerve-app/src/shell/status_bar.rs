//! The footer status bar, after the web app's `StatusBar.svelte`.
//!
//! Left: the left dock toggle, the project directory, the git branch with
//! its changes, running launches, conversations waiting for the user, and
//! fork progress (the web shows forks as toasts; this app has none).
//! Right: subscription usage, layout (zoom and panels), the daemon
//! connection, and the right dock toggle. Each right-hand chip opens a
//! popover.
//!
//! The data the bar needs and nothing else does (usage, release) lives here,
//! refreshed like the web: usage every 10s and on `usage.subscription.updated`,
//! the release check hourly. The daemon status is read by the hub on each
//! (re)connect (`ConnectionState::status`); the git summaries and the launches
//! are the hub's shared models (`hub.git`, `hub.launches`).

mod maintenance;
mod phone;
mod usage;

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use gpui::prelude::FluentBuilder;
use gpui::{
    Action, AnyElement, App, Context, Entity, Hsla, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity,
    Window, div, px, relative, rems,
};
use nerve_client::contracts::operations::{StatusLatestReleaseGet, UsageSubscriptionGet};
use nerve_client::contracts::{
    StatusLatestReleaseGetParams, UsageSubscriptionGetParams,
    UsageSubscriptionUpdatedNotice as Usage,
};
use nerve_ui::prelude::*;
use nerve_ui::style::{DEFAULT_REM_SIZE, MAX_REM_SIZE, MIN_REM_SIZE, STATUS_BAR_HEIGHT, radius};
use nerve_ui::window_frame::FrameGeometry;

use self::usage::{MeterTone, provider_label};
use super::dock::DockSide;
use super::workspace::Workspace;
use crate::actions::{
    FocusComposer, ToggleBottomDock, ToggleLeftDock, ToggleRightDock, ZoomIn, ZoomOut, ZoomReset,
};
use crate::activity::Indicator;
use crate::composer::state::Target;
use crate::git::GitRepo;
use crate::hub::{Hub, HubEvent};
use crate::model::assign;
use crate::project_index::ConversationsChanged;
use crate::projects::tilde_path;
use crate::settings::storage::maintenance::Maintenance;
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
    Maintenance,
}

pub struct StatusBar {
    hub: Entity<Hub>,
    workspace: WeakEntity<Workspace>,
    /// The newest snapshot per provider.
    usage: Vec<Usage>,
    usage_task: Option<Task<()>>,
    /// The server's cleanup, running or last run.
    maintenance: Maintenance,
    latest_release: Option<String>,
    open: Option<Pop>,
    tasks: Vec<Task<()>>,
    _polls: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl StatusBar {
    pub fn new(hub: Entity<Hub>, workspace: WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        let index = hub.read(cx).index.clone();
        let subscriptions = vec![
            cx.observe(&index, |_, _, cx| cx.notify()),
            // The conversations that wait for the user.
            cx.subscribe(&index, |_, index, changed: &ConversationsChanged, cx| {
                if index.read(cx).selected() == Some(changed.project_id.as_str()) {
                    cx.notify();
                }
            }),
            cx.observe(&hub.read(cx).open.clone(), |_, _, cx| cx.notify()),
            cx.observe(&hub.read(cx).send_state.clone(), |_, _, cx| cx.notify()),
            cx.observe(&hub.read(cx).connection.clone(), |_, _, cx| cx.notify()),
            cx.observe(&hub.read(cx).file_readout.clone(), |_, _, cx| cx.notify()),
            // The snapshot belongs to the hub's git model.
            cx.observe(&hub.read(cx).git.clone(), |_, _, cx| cx.notify()),
            // The running launches belong to the hub's launches model.
            cx.observe(&hub.read(cx).launches.clone(), |_, _, cx| cx.notify()),
            cx.subscribe(&hub, |this, _, event, cx| match event {
                HubEvent::WorkbenchConnected => this.load_workbench(cx),
                HubEvent::WorkbenchNotice { event_type, data } => this.notice(event_type, data, cx),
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
            hub,
            workspace,
            usage: Vec::new(),
            usage_task: None,
            maintenance: Maintenance::default(),
            latest_release: None,
            open: None,
            tasks: Vec::new(),
            _polls: polls,
            _subscriptions: subscriptions,
        };
        // Either channel may already be connected.
        this.load_workbench(cx);
        this
    }

    // ---------- data ----------

    fn load_workbench(&mut self, cx: &mut Context<Self>) {
        self.load_usage(cx);
        self.load_release(cx);
        self.load_maintenance(cx);
    }

    /// One request at a time: a slow provider API must not pile up polls.
    fn load_usage(&mut self, cx: &mut Context<Self>) {
        if self.usage_task.as_ref().is_some_and(|t| !t.is_ready()) {
            return;
        }
        let workbench = self.hub.read(cx).workbench.clone();
        self.usage_task = Some(cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<UsageSubscriptionGet>(&UsageSubscriptionGetParams(Default::default()))
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(result) => {
                    if assign(&mut this.usage, result.usage) {
                        cx.notify();
                    }
                }
                Err(e) => tracing::debug!("usage.subscription.get: {e}"),
            });
        }));
    }

    fn load_release(&mut self, cx: &mut Context<Self>) {
        let workbench = self.hub.read(cx).workbench.clone();
        self.tasks.retain(|t| !t.is_ready());
        self.tasks.push(cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<StatusLatestReleaseGet>(
                    &StatusLatestReleaseGetParams(Default::default()),
                )
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(release) => {
                    if assign(&mut this.latest_release, Some(release.version)) {
                        cx.notify();
                    }
                }
                Err(e) => tracing::debug!("status.latestRelease.get: {e}"),
            });
        }));
    }

    fn notice(&mut self, event_type: &str, data: &serde_json::Value, cx: &mut Context<Self>) {
        if event_type == "maintenance.updated" {
            return self.maintenance_notice(data, cx);
        }
        if event_type != "usage.subscription.updated" {
            return;
        }
        match serde_json::from_value::<Usage>(data.clone()) {
            Ok(update) => {
                self.usage.retain(|u| u.provider != update.provider);
                self.usage.push(update);
                cx.notify();
            }
            Err(e) => tracing::warn!("usage.subscription.updated: {e}"),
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
        let hub = self.hub.read(cx);
        let target = match hub.tabs(cx).active()? {
            TabKey::Conversation(id) => Target::Conversation(id.clone()),
            TabKey::Draft(id) => {
                let draft = hub.tabs(cx).draft(id)?;
                Target::Draft {
                    id: draft.id.clone(),
                    project_id: draft.project_id.clone(),
                }
            }
            TabKey::Diagram(_)
            | TabKey::LaunchOutput(_)
            | TabKey::Command(_)
            | TabKey::GitDiff(_)
            | TabKey::File(_)
            | TabKey::Compare(_)
            | TabKey::PullRequest(_)
            | TabKey::Issue(_)
            | TabKey::RequestPreview(_)
            | TabKey::ToolCall(_)
            | TabKey::History(_)
            | TabKey::Logs
            | TabKey::Settings(_) => return None,
        };
        let state = workspace.read(cx).composer.read(cx).state().clone();
        let model = state.read(cx).view(&target)?.resolution.model()?;
        Some(model.provider)
    }

    // ---------- left ----------

    fn project_chip(&self, phone: bool, cx: &App) -> Option<AnyElement> {
        let hub = self.hub.read(cx);
        let project = hub.selected_project(cx).and_then(|id| hub.project(id, cx));
        let (label, title) = match project {
            Some(p) if phone => (p.name.clone(), p.directory.clone()),
            Some(p) => {
                // The daemon's home, as the web: the daemon may run as
                // another user or on another machine.
                let home = hub
                    .connection
                    .read(cx)
                    .status()
                    .map(|d| d.storage.user_home.as_str())
                    .or(hub.index.read(cx).home());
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

    fn git_chip(&self, cx: &App) -> Option<AnyElement> {
        let git = self.hub.read(cx).git.read(cx);
        let snapshot = git.snapshot()?;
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
        let hub = self.hub.read(cx);
        let project = hub.selected_project(cx)?;
        let active = hub.launches.read(cx).running_count(project);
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
        let hub = self.hub.read(cx);
        let project = hub.selected_project(cx)?;
        let waiting: Vec<&str> = hub
            .conversations(project, cx)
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
                            this.hub.update(cx, |s, cx| s.open_conversation(id, cx));
                            window.dispatch_action(FocusComposer.boxed_clone(), cx);
                        })),
                )
                .into_any_element(),
        )
    }

    /// Forks in flight, then a fork that finished while its source was out
    /// of view, offered to open.
    fn fork_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hub = self.hub.read(cx);
        let send_state = hub.send_state.read(cx);
        if send_state.any_forking() {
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
        let title = send_state.forked_title()?;
        let label = format!("Forked to «{title}»");
        Some(
            Button::new("status-forked", label)
                .icon(IconName::GitFork)
                .size(ControlSize::Compact)
                .style(ButtonStyle::Tinted(Tone::Success))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.hub.update(cx, |s, cx| s.open_forked(cx));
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
                let label = match entry
                    .usage
                    .and_then(|u| u.plan_type.as_ref().and_then(Option::as_deref))
                {
                    Some(plan) => format!("{} · {plan}", provider_label(entry.provider)),
                    None => provider_label(entry.provider).to_string(),
                };
                let badge = entry
                    .active
                    .then(|| Badge::new("Active").into_any_element());
                v_flex()
                    .gap_2()
                    .px_3()
                    .pb_3()
                    .when(ix > 0, |el| {
                        el.border_t_1().border_color(c.border.variant).pt_2()
                    })
                    .child(
                        h_flex()
                            .justify_between()
                            .gap_2()
                            .child(Label::new(label).color(TextColor::Muted).truncate())
                            .children(badge),
                    )
                    .children(quota_list(entry.usage, now, &c))
                    .into_any_element()
            });
            panel(rems(18.))
                .child(header(
                    "Subscription usage",
                    updated.map(|t| format!("Updated {t}")),
                ))
                .children(sections)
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
            let zoom = |id: &'static str, icon, name, disabled: bool, action: Box<dyn Action>| {
                IconButton::new(id, icon, name)
                    .tooltip(None)
                    .disabled(disabled)
                    .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
            };
            let mut docks = vec![
                (
                    DockSide::Left,
                    "Left panel",
                    ToggleLeftDock.boxed_clone(),
                    shortcut(false),
                ),
                (
                    DockSide::Right,
                    "Right panel",
                    ToggleRightDock.boxed_clone(),
                    shortcut(true),
                ),
            ];
            if self.has_bottom_dock(cx) {
                docks.push((
                    DockSide::Bottom,
                    "Bottom panel",
                    ToggleBottomDock.boxed_clone(),
                    bottom_shortcut(),
                ));
            }
            // As an `OptionsMenu`'s rows.
            let rows = docks.into_iter().map(|(side, label, action, keys)| {
                let open = self.dock_open(side, cx);
                ButtonLike::new(SharedString::from(format!("status-dock-{label}")), label)
                    .role(Role::CheckBox)
                    .full_width()
                    .selected(open)
                    .toggled(open)
                    .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(Checkbox::new(open))
                            .child(div().flex_1().child(label))
                            .child(
                                Label::new(keys)
                                    .role(TextRole::Caption)
                                    .color(TextColor::Muted),
                            ),
                    )
            });
            panel(rems(15.))
                .child(header("Layout", None))
                .child(
                    h_flex()
                        .pl_3()
                        .pr_1p5()
                        .pb_2()
                        .child(
                            div()
                                .flex_1()
                                .child(Label::new("Zoom").color(TextColor::Muted)),
                        )
                        .child(
                            h_flex()
                                .id("status-zoom")
                                .role(Role::Group)
                                .aria_label("Zoom controls")
                                .gap_0p5()
                                .child(zoom(
                                    "status-zoom-reset",
                                    IconName::RotateCcw,
                                    "Reset zoom",
                                    rem == DEFAULT_REM_SIZE,
                                    ZoomReset.boxed_clone(),
                                ))
                                .child(zoom(
                                    "status-zoom-out",
                                    IconName::ZoomOut,
                                    "Zoom out",
                                    rem <= MIN_REM_SIZE,
                                    ZoomOut.boxed_clone(),
                                ))
                                .child(
                                    div()
                                        .w(rems(2.75))
                                        .flex()
                                        .justify_center()
                                        .child(format!("{percent}%")),
                                )
                                .child(zoom(
                                    "status-zoom-in",
                                    IconName::ZoomIn,
                                    "Zoom in",
                                    rem >= MAX_REM_SIZE,
                                    ZoomIn.boxed_clone(),
                                )),
                        ),
                )
                .child(strip(&c).v_flex().items_start().gap_px().children(rows))
        });
        Popover::new("status-layout-popover", trigger)
            .placement(PopoverPlacement::AboveEnd)
            .arrow(true)
            .when_some(panel, |p, panel| p.content(panel))
            .on_dismiss(self.dismiss(cx))
            .into_any_element()
    }

    fn daemon_popover(&self, phone: bool, cx: &mut Context<Self>) -> AnyElement {
        let hub = self.hub.read(cx);
        let connection = hub.connection.read(cx);
        let health = connection.health();
        let (tone, summary) = (health.tone(), health.summary());
        let owned = connection.owns_daemon();
        // The status below was read when the daemon last answered.
        let connected = connection.is_connected();
        let daemon_home = hub.daemon.home().map(Path::to_path_buf);
        let open = self.open == Some(Pop::Daemon);
        let daemon_status = open.then(|| connection.status().cloned()).flatten();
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
            let c = cx.theme().colors.clone();
            let status = daemon_status.as_ref();
            let uptime = status
                .and_then(|s| DateTime::parse_from_rfc3339(&s.started_at).ok())
                .and_then(|t| {
                    let minutes = (Utc::now() - t.with_timezone(&Utc)).num_seconds() as f64 / 60.;
                    usage::format_duration_minutes(minutes)
                });
            let index = match status {
                Some(s) if connected && s.storage.index_healthy => (Tone::Success, "Healthy"),
                Some(_) if connected => (Tone::Warning, "Rebuilding"),
                _ => (Tone::Neutral, "Unknown"),
            };
            let version = match status {
                Some(s) => {
                    let (label, outdated) =
                        version_label(&s.version, self.latest_release.as_deref());
                    (
                        if outdated { Tone::Info } else { Tone::Success },
                        label.into(),
                    )
                }
                None => (Tone::Neutral, SharedString::from("Unknown")),
            };
            let home = status.map(|s| s.storage.home.clone());
            let user_home = status.map(|s| s.storage.user_home.as_str());
            panel(rems(18.))
                .child(header(
                    "Nerve daemon",
                    uptime.filter(|_| connected).map(|t| format!("Up {t}")),
                ))
                .child(
                    v_flex()
                        .px_3()
                        .pb_2()
                        .child(check("Connection", tone, summary))
                        .child(check("Search index", index.0, index.1))
                        .child(check("Version", version.0, version.1))
                        .children(home.map(|home| {
                            h_flex()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .id("status-data-dir")
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_role(TextRole::Code)
                                        .text_color(c.text.muted)
                                        .tooltip(Tooltip::text(home.clone()))
                                        .child(tilde_path(&home, user_home)),
                                )
                                .child(
                                    // Its icon ends at the inset, as the values do.
                                    div().mr(px(-4.)).child(
                                        CopyButton::new("status-copy-data-dir", home)
                                            .label("Copy data folder path"),
                                    ),
                                )
                        })),
                )
                .children(self.daemon_actions(owned, daemon_home.clone(), cx))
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
        home: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mut actions: Vec<Button> = Vec::new();
        #[cfg(target_family = "wasm")]
        actions.push(
            Button::new("status-daemon-change", "Change server")
                .on_click(|_, _, cx| crate::web::change_server(cx)),
        );
        if owned {
            actions.push(
                Button::new("status-daemon-restart", "Restart")
                    .icon(IconName::RotateCcw)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open = None;
                        this.hub.read(cx).connection.read(cx).restart_daemon();
                        cx.notify();
                    })),
            );
        }
        if let Some(home) = home {
            let logs = home.join("logs");
            actions.push(
                Button::new("status-daemon-logs", "Logs")
                    .icon(IconName::FileText)
                    .on_click(move |_, _, cx| cx.open_with_system(&logs)),
            );
            let crashes = home.join("crashes");
            if crashes.is_dir() {
                actions.push(
                    Button::new("status-daemon-crashes", "Crash reports")
                        .icon(IconName::TriangleAlert)
                        .on_click(move |_, _, cx| cx.open_with_system(&crashes)),
                );
            }
        }
        (!actions.is_empty()).then(|| {
            strip(&cx.theme().colors)
                .flex_wrap()
                .gap_0p5()
                .children(actions)
                .into_any_element()
        })
    }

    /// The active file tab's cursor and format (Zed's status bar items):
    /// position and selection, indentation, line ending, encoding, language.
    fn file_readout(&self, cx: &App) -> Option<AnyElement> {
        let readout = self.hub.read(cx).file_readout.read(cx).clone()?;
        let item = |id: &'static str, text: String| chip(id).child(text);
        Some(
            h_flex()
                .flex_none()
                .gap_0p5()
                .id("file-readout")
                .child(item("file-position", readout.position()))
                .child(item("file-indent", readout.indent.clone()))
                .child(item("file-eol", readout.eol.to_string()))
                .child(item("file-encoding", readout.encoding.to_string()))
                .child(item("file-language", readout.language.to_string()))
                .into_any_element(),
        )
    }

    fn dock_open(&self, side: DockSide, cx: &App) -> bool {
        self.workspace
            .upgrade()
            .is_some_and(|w| w.read(cx).dock_open(side))
    }

    fn has_bottom_dock(&self, cx: &App) -> bool {
        self.workspace
            .upgrade()
            .is_some_and(|w| w.read(cx).has_bottom_panels())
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
            (DockSide::Bottom, true) => (
                IconName::PanelBottomClose,
                "bottom",
                ToggleBottomDock.boxed_clone(),
                "toggle-bottom",
            ),
            (DockSide::Bottom, false) => (
                IconName::PanelBottom,
                "bottom",
                ToggleBottomDock.boxed_clone(),
                "toggle-bottom",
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
        nerve_ui::perf_rendered!();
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
            .when(!phone, |el| el.children(self.git_chip(cx)))
            .children(self.launches_chip(cx))
            .children(self.approvals_chip(cx))
            .children(self.fork_status(cx));
        let right = h_flex()
            .flex_none()
            .gap_0p5()
            .when(!phone, |el| el.children(self.file_readout(cx)))
            .children(self.maintenance_popover(cx))
            .children(self.usage_popover(phone, cx))
            .when(!phone, |el| el.child(self.layout_popover(window, cx)))
            .child(self.daemon_popover(phone, cx))
            .when(self.has_bottom_dock(cx), |el| {
                el.child(self.dock_toggle(DockSide::Bottom, cx))
            })
            .child(self.dock_toggle(DockSide::Right, cx));
        h_flex()
            .id("status-bar")
            .role(Role::Status)
            .aria_label("Status bar")
            // Drawn as a cached view, which does not stretch its root.
            .w_full()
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

/// A clickable status bar item.
fn chip_button(id: &'static str, label: impl Into<SharedString>) -> ButtonLike {
    ButtonLike::new(id, label)
        .size(ControlSize::Compact)
        .muted()
}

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

/// A dock toggle's key binding, as the web formats it.
fn shortcut(right: bool) -> &'static str {
    match (cfg!(target_os = "macos"), right) {
        (true, false) => "⌘B",
        (true, true) => "⌥⌘B",
        (false, false) => "Ctrl+B",
        (false, true) => "Ctrl+Alt+B",
    }
}

fn bottom_shortcut() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘J"
    } else {
        "Ctrl+J"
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

// Popover panel parts. Header, rows and strips start at the same inset (`px_3`),
// so the three popovers line up.

fn panel(width: gpui::Rems) -> gpui::Div {
    v_flex()
        .w(nerve_ui::phone::panel_width(width))
        .text_role(TextRole::Ui)
}

fn header(title: &'static str, meta: Option<String>) -> PanelHeader {
    PanelHeader::new(title)
        .popover()
        .when_some(meta, |h, meta| h.count(meta))
}

/// Controls under a hairline at the end of a panel. The controls' own padding
/// brings their content to the panel's inset.
fn strip(c: &nerve_ui::theme::Colors) -> gpui::Div {
    h_flex()
        .px(px(3.))
        .py_1()
        .border_t_1()
        .border_color(c.border.variant)
}

/// One part of the daemon with its state.
fn check(name: &'static str, tone: Tone, value: impl Into<SharedString>) -> gpui::Div {
    let icon = match tone {
        Tone::Success => IconName::CircleCheck,
        Tone::Info => IconName::Info,
        Tone::Neutral => IconName::CircleDashed,
        _ => IconName::TriangleAlert,
    };
    h_flex()
        .h(rems(1.5))
        .gap_2()
        .child(
            div()
                .flex_none()
                .child(Icon::new(icon).size(IconSize::Medium).color(tone)),
        )
        .child(div().flex_none().child(name))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .justify_end()
                .child(Label::new(value).color(TextColor::Muted).truncate()),
        )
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
        .child(
            h_flex()
                .gap_2()
                .child(div().flex_none().child(label))
                .child(div().flex_1().min_w_0().children(caption.map(|text| {
                    Label::new(text)
                        .role(TextRole::Caption)
                        .color(TextColor::Muted)
                        .truncate()
                })))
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
        rows.push(property(&quota.label, usage::consumption_value(quota), tone).into_any_element());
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
    Label::new(text).color(TextColor::Muted).into_any_element()
}

/// A label and its value on one line; the value truncates.
fn property(label: &str, value: String, tone: Option<Tone>) -> gpui::Div {
    h_flex()
        .justify_between()
        .gap_4()
        .child(div().flex_none().child(label.to_string()))
        .child(
            div().min_w_0().flex_shrink(1.).child(
                Label::new(value)
                    .color(tone.map_or(TextColor::Default, TextColor::Status))
                    .truncate(),
            ),
        )
}

#[cfg(test)]
#[path = "tests/status_bar.rs"]
mod tests;
