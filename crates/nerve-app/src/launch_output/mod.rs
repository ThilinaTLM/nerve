//! Launch output in a centre tab: the web's `LaunchCenterHost` and
//! `LaunchOutputPane`. One tab per launch entry ([`entry`]); it shows one of
//! the entry's runs, with the run's status, command, time and exit facts and
//! its Restart / Stop controls over a [`LogView`] fed by a
//! [`source::LaunchLogSource`].
//!
//! The pane reads runs from the shared [`LaunchModel`] and follows its
//! changes. Which run a tab shows is the tab's own state
//! ([`crate::tabs::LaunchOutputTab`]): it follows the newest run, so it moves
//! on when the launch starts again from anywhere, unless the reader picked an
//! earlier run. A command tab reuses the same pieces: [`LogView`] over its own `LogSource`, [`status`] for its
//! glyph and elapsed time, and the tab strip's `CentreTab`.

pub mod entry;
pub mod source;
pub mod status;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, anchored, deferred, div,
};
use nerve_client::Client;
use nerve_client::contracts::operations::{LaunchCancel, LaunchRestart};
use nerve_ui::components::{
    ButtonLike, ButtonStyle, ContextMenu, EmptyState, FloatingLayer, FloatingNotice,
    FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup, MenuEntry, Tooltip,
};
use nerve_ui::prelude::*;
use serde_json::json;

use crate::hub::{Hub, HubEvent};
use crate::launches::LaunchModel;
use crate::launches::projection::run_time_label;
use crate::launches::types::{LaunchRecord, LaunchStatus};
use crate::tabs::TabKey;
use crate::views::log_view::{LogSource, LogView, LogWindow};

use self::source::{LaunchLogSource, workbench_fetch};

/// The run being shown and its output.
struct Shown {
    run: LaunchRecord,
    /// Tells the log source whether the run can still write.
    live: Rc<Cell<bool>>,
    logs: Entity<LogWindow>,
    view: Entity<LogView>,
}

/// What the tab strip needs of a launch tab.
#[derive(Clone, Debug, PartialEq)]
pub struct TabFacts {
    pub title: SharedString,
    pub tooltip: SharedString,
    /// `None` while the entry's runs are not known.
    pub status: Option<LaunchStatus>,
}

pub struct LaunchOutputPane {
    entry: String,
    hub: Entity<Hub>,
    launches: Entity<LaunchModel>,
    workbench: Client,
    /// The tab is the active one: its output is kept live.
    active: bool,
    shown: Option<Shown>,
    /// Stopping or restarting failed.
    error: Option<String>,
    /// The run history menu's position.
    history: Option<Point<Pixels>>,
    /// Redraws the elapsed time while the run lives.
    ticker: Option<Task<()>>,
    /// A stop or restart is in flight.
    busy: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl LaunchOutputPane {
    pub fn new(entry: String, hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let (launches, workbench) = {
            let s = hub.read(cx);
            (s.launches.clone(), s.workbench.clone())
        };
        let subscriptions = vec![
            cx.observe(&launches, |this, _, cx| this.sync(cx)),
            cx.observe(&hub.read(cx).open.clone(), |this, _, cx| this.sync(cx)),
            cx.subscribe(&hub, |this, _, event: &HubEvent, cx| match event {
                HubEvent::WorkbenchNotice { event_type, data } if event_type == "launch.output" => {
                    let id = data["launchId"].as_str();
                    if let Some(shown) = this
                        .shown
                        .as_ref()
                        .filter(|s| Some(s.run.id.as_str()) == id)
                    {
                        shown.logs.update(cx, |logs, cx| logs.refresh(cx));
                    }
                }
                // Events may have been missed meanwhile.
                HubEvent::WorkbenchConnected => {
                    if let Some(shown) = &this.shown {
                        shown.logs.update(cx, |logs, cx| logs.refresh(cx));
                    }
                }
                _ => {}
            }),
        ];
        let mut pane = Self {
            entry,
            hub,
            launches,
            workbench,
            active: false,
            shown: None,
            error: None,
            history: None,
            ticker: None,
            busy: None,
            _subscriptions: subscriptions,
        };
        pane.sync(cx);
        pane
    }

    /// Reloads the entry's runs and the shown output (`Refresh` on its tab).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.launches
            .update(cx, |model, cx| model.refresh_launches(cx));
        if let Some(shown) = &self.shown {
            shown.logs.update(cx, |logs, cx| logs.refresh(cx));
        }
        cx.notify();
    }

    /// The selected text, while the output has the focus.
    pub fn selected_text(&self, window: &Window, cx: &gpui::App) -> Option<String> {
        self.shown
            .as_ref()?
            .view
            .read(cx)
            .focused_selection(window, cx)
    }

    /// Keeps the output live while the tab is the active one.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active == active {
            return;
        }
        self.active = active;
        if let Some(shown) = &self.shown {
            shown
                .logs
                .update(cx, |logs, cx| logs.set_active(active, cx));
        }
    }

    /// The run's title for the tab strip: its name, else its command.
    fn title_of(run: &LaunchRecord) -> String {
        run.display_name
            .as_deref()
            .or(run.name.as_deref())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(&run.command)
            .to_string()
    }

    pub fn tab_facts(&self) -> TabFacts {
        match &self.shown {
            Some(shown) => TabFacts {
                title: Self::title_of(&shown.run).into(),
                tooltip: format!("{}\n{}", shown.run.command, shown.run.status.label()).into(),
                status: Some(shown.run.status),
            },
            None => TabFacts {
                title: "Launch".into(),
                tooltip: "Launch output".into(),
                status: None,
            },
        }
    }

    /// Follows the model and the tab's selection: shows the right run, with
    /// its own output window, and closes the tab when the entry is gone.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let selected = self
            .hub
            .read(cx)
            .tabs(cx)
            .launch_output(&self.entry)
            .and_then(|t| t.run_id.clone());
        let model = self.launches.read(cx);
        let run = entry::shown_run(model.launches(), &self.entry, selected.as_deref()).cloned();
        if run.is_none() && !model.launches().is_empty() {
            // Runs are known and none belongs to the entry: it was removed.
            let (hub, key) = (self.hub.clone(), TabKey::LaunchOutput(self.entry.clone()));
            cx.defer(move |cx| hub.update(cx, |s, cx| s.close_tab(&key, cx)));
        }
        match (run, &mut self.shown) {
            (Some(run), Some(shown)) if shown.run.id == run.id => {
                shown.live.set(run.status.is_active());
                // A status change (the run ended) needs a last catch-up.
                if shown.run.status != run.status {
                    shown.logs.update(cx, |logs, cx| logs.refresh(cx));
                }
                if shown.run != run {
                    shown.view.update(cx, |view, cx| {
                        view.set_command(Some(run.command.clone().into()), cx)
                    });
                    shown.run = run;
                }
            }
            (Some(run), _) => self.show(run, cx),
            (None, _) => self.shown = None,
        }
        self.update_ticker(cx);
        cx.notify();
    }

    fn show(&mut self, run: LaunchRecord, cx: &mut Context<Self>) {
        let live = Rc::new(Cell::new(run.status.is_active()));
        let source: Rc<dyn LogSource> = Rc::new(LaunchLogSource::new(
            run.id.clone(),
            workbench_fetch(self.workbench.clone()),
            live.clone(),
        ));
        let logs = cx.new(|_| LogWindow::new(source));
        let active = self.active;
        logs.update(cx, |logs, cx| logs.set_active(active, cx));
        let view = {
            let (id, logs, command) = (run.id.clone(), logs.clone(), run.command.clone());
            cx.new(|cx| {
                LogView::new(format!("launch-log-{id}"), logs, cx)
                    .command(command)
                    .empty_label("No logs captured.")
            })
        };
        self.error = None;
        if self.active {
            // Its row stays marked when the tab moves to a new run.
            let id = run.id.clone();
            self.launches
                .update(cx, |m, cx| m.set_active_launch(Some(id), cx));
        }
        self.shown = Some(Shown {
            run,
            live,
            logs,
            view,
        });
    }

    fn update_ticker(&mut self, cx: &mut Context<Self>) {
        let running = self
            .shown
            .as_ref()
            .is_some_and(|s| s.run.status.is_active());
        if !running {
            self.ticker = None;
        } else if self.ticker.is_none() {
            self.ticker = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        }
    }

    // ---------- actions ----------

    fn select_run(&mut self, run_id: &str, cx: &mut Context<Self>) {
        if let Some(run) = self.launches.read(cx).launch(run_id).cloned() {
            self.hub.update(cx, |s, cx| s.show_launch_run(&run, cx));
        }
    }

    fn cancel(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(id) = self.shown.as_ref().map(|s| s.run.id.clone()) else {
            return;
        };
        let params = if force {
            json!({ "launchId": id, "signal": "SIGKILL", "reason": "force_kill" })
        } else {
            json!({ "launchId": id })
        };
        let workbench = self.workbench.clone();
        self.error = None;
        self.busy = Some(cx.spawn(async move |this, cx| {
            let result = workbench.request_json::<LaunchCancel>(params).await;
            let _ = this.update(cx, |this, cx| {
                this.finish(
                    result.map(drop).map_err(|e| e.to_string()),
                    "Could not stop the launch",
                    cx,
                )
            });
        }));
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.shown.as_ref().map(|s| s.run.id.clone()) else {
            return;
        };
        let workbench = self.workbench.clone();
        self.error = None;
        self.busy = Some(cx.spawn(async move |this, cx| {
            let result = workbench
                .request_json::<LaunchRestart>(json!({ "launchId": id }))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.finish(
                    result.map(drop).map_err(|e| e.to_string()),
                    "Could not restart the launch",
                    cx,
                )
            });
        }));
    }

    fn finish(&mut self, result: Result<(), String>, what: &str, cx: &mut Context<Self>) {
        self.busy = None;
        if let Err(e) = result {
            self.error = Some(format!("{what}: {e}"));
        }
        self.launches
            .update(cx, |model, cx| model.refresh_launches(cx));
        cx.notify();
    }

    // ---------- rendering ----------

    /// The floating controls: run (status, time, history) and Restart, Stop
    /// or Force kill, as the web's `LaunchRunDock`. The command is in the
    /// tab's tooltip.
    fn controls(&self, shown: &Shown, cx: &mut Context<Self>) -> FloatingToolbar {
        let c = cx.theme().colors.clone();
        let run = &shown.run;
        let runs = entry::entry_runs(self.launches.read(cx).launches(), &self.entry).len();
        let elapsed = status::elapsed_ms(run, chrono::Utc::now()).map(status::format_elapsed);
        let busy = self.busy.is_some();
        let mut facts = vec![run_time_label(&run.started_at)];
        facts.extend(elapsed);
        facts.extend(status::exit_label(run));
        let facts: SharedString = facts.join(" \u{b7} ").into();

        let when: AnyElement = if runs > 1 {
            ButtonLike::new("launch-run", "Run history")
                .style(ButtonStyle::Ghost)
                .size(ControlSize::Small)
                .tooltip("Run history", None)
                .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                    this.history = Some(event.position());
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .gap_1()
                        .child(status::status_glyph(run.status))
                        .child(div().text_color(c.text.default).child(facts))
                        .child(Icon::new(IconName::ChevronDown).size(IconSize::XSmall)),
                )
                .into_any_element()
        } else {
            h_flex()
                .id("launch-run")
                .h(ControlSize::Small.height())
                .px_1p5()
                .gap_1()
                .text_role(TextRole::Ui)
                .text_color(c.text.default)
                .child(status::status_glyph(run.status))
                .child(facts)
                .tooltip(Tooltip::text(run.status.label()))
                .into_any_element()
        };

        let mut actions = FloatingToolbarGroup::new();
        if run.status == LaunchStatus::Stopping {
            actions = actions.child(
                FloatingToolbarButton::new("launch-kill", "Force kill launch")
                    .icon(IconName::Skull)
                    .destructive()
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel(true, cx))),
            );
        } else {
            actions = actions.child(
                FloatingToolbarButton::new("launch-restart", "Restart launch")
                    .icon(IconName::RotateCw)
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.restart(cx))),
            );
            if matches!(
                run.status,
                LaunchStatus::Starting | LaunchStatus::Running | LaunchStatus::Ready
            ) {
                actions = actions.child(
                    FloatingToolbarButton::new("launch-stop", "Stop launch")
                        .icon(IconName::Square)
                        .destructive()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel(false, cx))),
                );
            }
        }
        let navigation = shown.view.update(cx, |view, cx| view.navigation(cx));
        FloatingToolbar::new("launch-controls", "Launch controls")
            .group(FloatingToolbarGroup::new().child(when))
            .group(actions)
            .reveals(navigation)
    }

    fn history_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = self.history?;
        let shown = self.shown.as_ref()?;
        let this = cx.entity().downgrade();
        let model = self.launches.read(cx);
        let entries = entry::entry_runs(model.launches(), &self.entry)
            .into_iter()
            .map(|run| {
                let id = run.id.clone();
                let this = this.clone();
                MenuEntry::item(run_time_label(&run.started_at), move |_, cx| {
                    let _ = this.update(cx, |pane, cx| pane.select_run(&id, cx));
                })
                .icon(match status::glyph_of(run.status) {
                    status::Glyph::Spinner => IconName::LoaderCircle,
                    status::Glyph::Icon(icon, _) | status::Glyph::Quiet(icon) => icon,
                })
                .disabled(run.id == shown.run.id)
            })
            .collect();
        let dismiss = cx.entity().downgrade();
        let out = cx.entity().downgrade();
        Some(
            deferred(
                anchored()
                    // The controls are at the bottom, so it opens upwards.
                    .anchor(Anchor::BottomRight)
                    .position(position)
                    .snap_to_window()
                    .child(
                        div()
                            .on_mouse_down_out(move |_, _, cx| {
                                let _ = out.update(cx, |pane, cx| {
                                    pane.history = None;
                                    cx.notify();
                                });
                            })
                            .child(
                                ContextMenu::new("launch-history", entries)
                                    .aria_label("Run history")
                                    .on_dismiss(move |_, cx| {
                                        let _ = dismiss.update(cx, |pane, cx| {
                                            pane.history = None;
                                            cx.notify();
                                        });
                                    }),
                            ),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

impl Render for LaunchOutputPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let Some(shown) = &self.shown else {
            return v_flex()
                .flex_1()
                .min_h_0()
                .child(
                    EmptyState::new(
                        "Launch not found.",
                        "The launch may have been removed or is no longer available.",
                    )
                    .icon(IconName::Terminal),
                )
                .into_any_element();
        };
        let view = shown.view.clone();
        let layer = FloatingLayer::new().bottom_end(self.controls(shown, cx));
        let mut layer = view.update(cx, |view, cx| view.notices(layer, cx));
        if let Some(error) = self.error.clone() {
            let this = cx.entity().downgrade();
            layer = layer.top_start(
                FloatingNotice::new("launch-error", error)
                    .warning()
                    .on_dismiss(move |_, _, cx| {
                        let _ = this.update(cx, |pane, cx| {
                            pane.error = None;
                            cx.notify();
                        });
                    }),
            );
        }
        v_flex()
            .id("launch-output")
            .relative()
            .size_full()
            .min_h_0()
            .bg(c.surface.editor)
            .child(div().flex_1().min_h_0().child(view))
            .child(layer)
            .children(self.history_menu(cx))
            .into_any_element()
    }
}
