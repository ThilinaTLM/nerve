//! "Quit Nerve?": asked when quitting would stop running work, which is only
//! when this app started the daemon (it shuts down with the client).
//!
//! What the daemon does then: running turns are aborted and marked
//! interrupted on its next start, background commands and launches are
//! killed. Questions, approvals and plan reviews are stored and survive.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, SharedString, Styled, Subscription, WeakEntity, Window,
    div,
};
use nerve_client::DaemonState;
use nerve_client::contracts::{ConversationSummary, ConversationSummaryStatus};
use nerve_ui::components::{Button, ButtonStyle, DialogShell, DialogSize, ModalLayer};
use nerve_ui::prelude::*;

use crate::hub::Hub;
use crate::launches::types::LaunchRecord;
use crate::project_index::ConversationsChanged;

/// Rows of each list before "and N more".
const SHOWN: usize = 6;

/// One thing quitting would stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub project: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub conversations: Vec<Item>,
    pub launches: Vec<Item>,
}

impl Work {
    /// `projects` are (id, name, top-level conversations).
    pub fn collect<'a>(
        projects: impl IntoIterator<Item = (&'a str, &'a str, &'a [ConversationSummary])>,
        launches: &[LaunchRecord],
    ) -> Self {
        let mut names = std::collections::HashMap::new();
        let mut work = Work::default();
        for (id, project, conversations) in projects {
            names.insert(id, project);
            work.conversations
                .extend(
                    conversations
                        .iter()
                        .filter(|c| is_working(c))
                        .map(|c| Item {
                            name: c.title.clone(),
                            project: Some(project.to_string()),
                        }),
                );
        }
        work.launches = launches
            .iter()
            .filter(|l| l.status.is_active())
            .map(|l| Item {
                name: l
                    .display_name
                    .clone()
                    .or_else(|| l.name.clone())
                    .unwrap_or_else(|| l.command.clone()),
                project: l
                    .project_id
                    .as_deref()
                    .and_then(|id| names.get(id))
                    .map(|name| name.to_string()),
            })
            .collect();
        work
    }

    pub fn is_empty(&self) -> bool {
        self.conversations.is_empty() && self.launches.is_empty()
    }
}

/// Whether quitting loses work of this conversation: its turn is running, or
/// a sub-agent or background command below it is (`pending_work`). One that
/// only waits for the user keeps its question for the next start.
pub fn is_working(summary: &ConversationSummary) -> bool {
    summary.status == ConversationSummaryStatus::Running || summary.pending_work
}

/// What quitting puts at stake.
#[derive(Debug, PartialEq, Eq)]
pub enum Stakes {
    Nothing,
    /// The connection is down, so what the daemon runs is not known.
    Unknown,
    Running(Work),
}

impl Stakes {
    /// `owned` is the state of the daemon this app started; `None` when
    /// another process owns it, so quitting stops nothing.
    pub fn of(
        owned: Option<&DaemonState>,
        ever_connected: bool,
        connected: bool,
        work: impl FnOnce() -> Work,
    ) -> Self {
        match owned {
            // No daemon process is left to stop.
            None
            | Some(
                DaemonState::Adopted | DaemonState::Failed { .. } | DaemonState::Restarting { .. },
            ) => Stakes::Nothing,
            // Before the first connection this app's daemon is still starting.
            Some(_) if !connected && !ever_connected => Stakes::Nothing,
            Some(_) if !connected => Stakes::Unknown,
            Some(_) => {
                let work = work();
                if work.is_empty() {
                    Stakes::Nothing
                } else {
                    Stakes::Running(work)
                }
            }
        }
    }

    pub fn current(hub: &Hub, cx: &gpui::App) -> Self {
        let connection = hub.connection.read(cx);
        Self::of(
            connection.owned_daemon(),
            connection.ever_connected(),
            connection.is_connected(),
            || {
                let index = hub.index.read(cx);
                Work::collect(
                    index.projects().iter().map(|p| {
                        (
                            p.id.as_str(),
                            p.name.as_str(),
                            index.conversations(&p.id, cx),
                        )
                    }),
                    hub.launches.read(cx).launches(),
                )
            },
        )
    }
}

/// The dialog. It reads the hub on every draw, so its list follows the work.
pub struct QuitDialog {
    focus: FocusHandle,
    hub: Entity<Hub>,
    _subscriptions: Vec<Subscription>,
}

impl QuitDialog {
    /// Opens the dialog; the returned handle is alive while it is open.
    pub fn open(hub: Entity<Hub>, window: &mut Window, cx: &mut gpui::App) -> WeakEntity<Self> {
        let view = cx.new(|cx| {
            let (connection, index, launches) = {
                let hub = hub.read(cx);
                (
                    hub.connection.clone(),
                    hub.index.clone(),
                    hub.launches.clone(),
                )
            };
            Self {
                focus: cx.focus_handle(),
                _subscriptions: vec![
                    cx.observe(&connection, |_, _, cx| cx.notify()),
                    cx.observe(&index, |_, _, cx| cx.notify()),
                    cx.subscribe(&index, |_, _, _: &ConversationsChanged, cx| cx.notify()),
                    cx.observe(&launches, |_, _, cx| cx.notify()),
                ],
                hub,
            }
        });
        let weak = view.downgrade();
        ModalLayer::open(view, Default::default(), window, cx);
        weak
    }
}

impl Focusable for QuitDialog {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

/// A headed list of at most [`SHOWN`] rows. Long names wrap.
fn section(heading: &'static str, items: &[Item]) -> gpui::Div {
    div()
        .v_flex()
        .gap_0p5()
        .child(Label::new(heading).color(TextColor::Muted))
        .children(items.iter().take(SHOWN).map(|item| {
            let text = match &item.project {
                Some(project) => format!("{} · {project}", item.name),
                None => item.name.clone(),
            };
            div().min_w_0().child(SharedString::from(text))
        }))
        .when(items.len() > SHOWN, |list| {
            list.child(
                Label::new(format!("and {} more", items.len() - SHOWN)).color(TextColor::Muted),
            )
        })
}

impl Render for QuitDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let stakes = Stakes::current(self.hub.read(cx), cx);
        let description: SharedString = match &stakes {
            Stakes::Nothing => "Nothing is running any more.".into(),
            Stakes::Unknown => "Nerve has lost its connection to the daemon, so it can't tell \
                 what is running. Quitting stops the daemon and anything it is still running."
                .into(),
            Stakes::Running(work) if work.conversations.is_empty() => {
                "Quitting stops these launches. They are not started again.".into()
            }
            Stakes::Running(_) => "Quitting stops this work. Interrupted agents do not continue \
                 where they left off; background commands and launches are not started again. A \
                 conversation may run again at the next start to handle a stopped command or \
                 sub-agent."
                .into(),
        };
        let focus = self.focus.clone();
        div()
            .min_w_0()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                // Enter cancels, unless a button has the focus.
                if event.keystroke.key == "enter" && focus.is_focused(window) {
                    ModalLayer::close(window, cx);
                }
            })
            .child(
                DialogShell::new("quit-guard", &self.focus, "Quit Nerve?")
                    .size(DialogSize::Confirm)
                    .description(description)
                    .map(|dialog| match stakes {
                        Stakes::Running(work) => dialog
                            .when(!work.conversations.is_empty(), |d| {
                                d.child(section("Conversations", &work.conversations))
                            })
                            .when(!work.launches.is_empty(), |d| {
                                d.child(section("Launches", &work.launches))
                            }),
                        _ => dialog,
                    })
                    .footer(
                        Button::new("quit-cancel", "Cancel")
                            .style(ButtonStyle::Outlined)
                            .on_click(|_, window, cx| ModalLayer::close(window, cx)),
                    )
                    .footer(
                        Button::new("quit-confirm", "Quit")
                            .style(ButtonStyle::Destructive)
                            .on_click(|_, _, cx| cx.quit()),
                    ),
            )
    }
}

#[cfg(test)]
#[path = "tests/quit_guard.rs"]
mod tests;
