//! A background command's output in a centre tab, as the web's
//! `AsyncBashCenterHost` and `AsyncBashOutputPane`. It shows the command's
//! streaming output through a [`LogView`] whose [`AsyncBashLogSource`] pages
//! the run's output file by byte offset, with the command's status, duration
//! and exit code, and Stop while it runs.

pub mod source;
pub mod status;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use chrono::Utc;
use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
};
use nerve_client::Client;
use nerve_client::contracts::operations::AsyncBashCancel;
use nerve_client::contracts::{AsyncBash, AsyncBashCancelParams, AsyncBashStatus};
use nerve_ui::components::{
    FloatingLayer, FloatingNotice, FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup,
};
use nerve_ui::prelude::*;

use crate::hub::{Hub, HubEvent};
use crate::views::log_view::{LogSource, LogView, LogWindow};

use self::source::{AsyncBashLogSource, conversation_fetch};

/// What the tab strip needs of a command tab.
#[derive(Clone, Debug, PartialEq)]
pub struct TabFacts {
    pub title: SharedString,
    pub tooltip: SharedString,
    /// `None` while the command is not known yet.
    pub status: Option<AsyncBashStatus>,
}

/// The tab strip's label for a command: its first line, else "Bash · id".
pub fn title(command: &str, id: &str) -> String {
    let line = command.trim().lines().next().unwrap_or("").trim();
    if line.is_empty() {
        format!("Bash · {id}")
    } else {
        line.to_string()
    }
}

pub struct CommandOutputPane {
    bash_id: String,
    client: Client,
    /// The command text when the run's record is not known yet (a restored
    /// tab): the tab title and the log heading.
    command: SharedString,
    /// The run's state as the log source last saw it.
    shared_bash: Rc<RefCell<Option<AsyncBash>>>,
    bash: Option<AsyncBash>,
    logs: Entity<LogWindow>,
    view: Entity<LogView>,
    /// The tab is active: its output is kept live.
    active: bool,
    /// Stopping failed.
    error: Option<String>,
    /// A stop request is in flight.
    busy: Option<Task<()>>,
    /// Redraws the elapsed time while the command lives.
    ticker: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl CommandOutputPane {
    pub fn new(
        conversation_id: String,
        bash_id: String,
        command: String,
        hub: Entity<Hub>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (client, initial) = {
            let s = hub.read(cx);
            (s.client(), s.commands.read(cx).get(&bash_id).cloned())
        };
        let shared_bash = Rc::new(RefCell::new(initial.clone()));
        let source: Rc<dyn LogSource> = Rc::new(AsyncBashLogSource::new(
            conversation_id,
            bash_id.clone(),
            conversation_fetch(client.clone()),
            shared_bash.clone(),
        ));
        let logs = cx.new(|_| LogWindow::new(source));
        let view = {
            let (id, logs, command) = (bash_id.clone(), logs.clone(), command.clone());
            cx.new(|cx| {
                LogView::new(format!("command-log-{id}"), logs, cx)
                    .command(command)
                    .empty_label("No output yet.")
            })
        };
        let subscriptions = vec![
            cx.subscribe(&hub, |this, _, event: &HubEvent, cx| {
                this.on_hub_event(event, cx)
            }),
            cx.observe(&logs, |this, _, cx| this.sync_from_source(cx)),
            cx.observe(&hub.read(cx).commands.clone(), |this, commands, cx| {
                let bash = commands.read(cx).get(&this.bash_id).cloned();
                this.command_changed(bash, cx);
            }),
        ];
        let mut pane = Self {
            bash_id,
            client,
            command: command.into(),
            shared_bash,
            bash: initial.clone(),
            logs,
            view,
            active: false,
            error: None,
            busy: None,
            ticker: None,
            _subscriptions: subscriptions,
        };
        if let Some(bash) = &initial
            && !bash.command.trim().is_empty()
        {
            pane.command = bash.command.clone().into();
            pane.update_view_command(cx);
        }
        pane.update_ticker(cx);
        pane
    }

    /// Catches the output up with the daemon (`Refresh` on its tab).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.logs.update(cx, |logs, cx| logs.refresh(cx));
        self.sync_from_source(cx);
        cx.notify();
    }

    /// The selected text, while the output has the focus.
    pub fn selected_text(&self, window: &Window, cx: &gpui::App) -> Option<String> {
        self.view.read(cx).focused_selection(window, cx)
    }

    /// Keeps the output live while the tab is the active one.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active == active {
            return;
        }
        self.active = active;
        self.logs.update(cx, |logs, cx| logs.set_active(active, cx));
        if active {
            self.update_ticker(cx);
        }
    }

    pub fn tab_facts(&self) -> TabFacts {
        let command = self
            .bash
            .as_ref()
            .map(|bash| bash.command.as_str())
            .unwrap_or(self.command.as_ref());
        let label = title(command, &self.bash_id);
        let full = command.trim();
        let tooltip = if full.is_empty() {
            format!("Bash · {}", self.bash_id)
        } else {
            format!("{full} · {}", self.bash_id)
        };
        TabFacts {
            title: label.into(),
            tooltip: tooltip.into(),
            status: self.bash.as_ref().map(|bash| bash.status),
        }
    }

    fn on_hub_event(&mut self, event: &HubEvent, cx: &mut Context<Self>) {
        match event {
            HubEvent::Connected if self.active => {
                self.logs.update(cx, |logs, cx| logs.jump_to_latest(cx));
            }
            _ => {}
        }
    }

    fn command_changed(&mut self, bash: Option<AsyncBash>, cx: &mut Context<Self>) {
        let Some(bash) = bash.filter(|bash| self.bash.as_ref() != Some(bash)) else {
            return;
        };
        *self.shared_bash.borrow_mut() = Some(bash.clone());
        self.apply_bash(Some(bash), cx);
        self.logs.update(cx, |logs, cx| logs.refresh(cx));
        self.update_ticker(cx);
        cx.notify();
    }

    /// Picks up the state the log source last received with a response.
    fn sync_from_source(&mut self, cx: &mut Context<Self>) {
        let next = self.shared_bash.borrow().clone();
        if self.apply_bash(next, cx) {
            self.update_ticker(cx);
            cx.notify();
        }
    }

    fn apply_bash(&mut self, next: Option<AsyncBash>, cx: &mut Context<Self>) -> bool {
        if self.bash == next {
            return false;
        }
        if let Some(bash) = &next
            && !bash.command.trim().is_empty()
            && self.command.as_ref() != bash.command.as_str()
        {
            self.command = bash.command.clone().into();
            self.logs.update(cx, |logs, cx| logs.refresh(cx));
            self.update_view_command(cx);
        }
        self.bash = next;
        true
    }

    fn update_view_command(&self, cx: &mut Context<Self>) {
        let command = self.command.clone();
        self.view
            .update(cx, |view, cx| view.set_command(Some(command), cx));
    }

    fn update_ticker(&mut self, cx: &mut Context<Self>) {
        let running = self
            .bash
            .as_ref()
            .is_some_and(|bash| bash.status == AsyncBashStatus::Running);
        if !running {
            self.ticker = None;
            return;
        }
        if self.ticker.is_some() {
            return;
        }
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this.update(cx, |this, cx| {
                    let next = this.shared_bash.borrow().clone();
                    this.apply_bash(next, cx);
                    cx.notify();
                    this.bash
                        .as_ref()
                        .is_some_and(|bash| bash.status == AsyncBashStatus::Running)
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let client = self.client.clone();
        let bash_id = self.bash_id.clone();
        self.error = None;
        self.busy = Some(cx.spawn(async move |this, cx| {
            let result = client
                .request::<AsyncBashCancel>(&AsyncBashCancelParams { bash_id })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                if let Err(e) = result {
                    this.error = Some(format!("Could not stop command: {e}"));
                }
                this.logs.update(cx, |logs, cx| logs.refresh(cx));
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn controls(&self, cx: &mut Context<Self>) -> Option<FloatingToolbar> {
        let bash = self.bash.as_ref()?;
        let c = cx.theme().colors.clone();
        let facts = h_flex()
            .id("command-facts")
            .h(ControlSize::Small.height())
            .px_1p5()
            .gap_1()
            .flex_none()
            .text_role(TextRole::Ui)
            .text_color(c.text.muted)
            .when(!bash.working_directory.trim().is_empty(), |el| {
                el.tooltip(Tooltip::text(bash.working_directory.clone()))
            })
            .child(status::status_glyph(bash.status))
            .child(div().child(status::duration_label(bash, Utc::now())))
            .children(status::exit_label(bash).map(|label| div().child(label)));
        let navigation = self.view.update(cx, |view, cx| view.navigation(cx));
        let mut toolbar = FloatingToolbar::new("command-controls", "Command controls")
            .group(FloatingToolbarGroup::new().child(facts))
            .reveals(navigation);
        if bash.status == AsyncBashStatus::Running {
            toolbar = toolbar.group(
                FloatingToolbarGroup::new().child(
                    FloatingToolbarButton::new("command-stop", "Stop command")
                        .icon(IconName::Square)
                        .destructive()
                        .disabled(self.busy.is_some())
                        .on_click(cx.listener(|this, _, _, cx| this.stop(cx))),
                ),
            );
        }
        Some(toolbar)
    }
}

impl Render for CommandOutputPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let view = self.view.clone();
        let mut layer = FloatingLayer::new();
        if let Some(controls) = self.controls(cx) {
            layer = layer.bottom_end(controls);
        }
        layer = view.update(cx, |view, cx| view.notices(layer, cx));
        if let Some(error) = self.error.clone() {
            let this = cx.entity().downgrade();
            layer = layer.top_start(
                FloatingNotice::new("command-error", error)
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
            .id("command-output")
            .relative()
            .size_full()
            .min_h_0()
            .bg(c.surface.editor)
            .child(div().flex_1().min_h_0().child(view))
            .child(layer)
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
