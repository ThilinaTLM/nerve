//! The keyboard commands the window handles (`actions.rs` binds them).

use gpui::{App, Context, Focusable as _, InteractiveElement, KeyDownEvent, Window};

use super::Workspace;
use crate::actions::*;
use crate::panels::{ConversationsPanel, SearchPanel};
use crate::shell::go_to_file::GoToFile as GoToFileDialog;
use crate::tabs::TabKey;
use crate::views::composer::CycleValue;

/// A longer selection is not what someone wants to search for.
const MAX_SELECTION_QUERY: usize = 200;

impl Workspace {
    /// Adds the handlers. A context menu keeps the keys to itself.
    pub(super) fn key_handlers<E: InteractiveElement>(&self, root: E, cx: &mut Context<Self>) -> E {
        root.on_action(
            cx.listener(|this, _: &NewConversationFromProject, window, cx| {
                if this.menu.is_none() {
                    this.toggle_projects(window, cx);
                }
            }),
        )
        .on_action(cx.listener(|this, _: &OpenFolder, window, cx| {
            if this.menu.is_none() {
                this.prompt_open_folder(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &SearchConversations, window, cx| {
            if this.menu.is_none() {
                this.search_conversations(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &GoToFile, window, cx| {
            if this.menu.is_none() {
                this.go_to_file(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &SearchInFiles, window, cx| {
            if this.menu.is_none() {
                this.search_in_files(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &ToggleHistory, _, cx| {
            if this.menu.is_none() {
                this.toggle_history(cx);
            }
        }))
        .on_action(cx.listener(|this, _: &PreviousTab, window, cx| {
            this.step_tab(-1, window, cx);
        }))
        .on_action(cx.listener(|this, _: &NextTab, window, cx| {
            this.step_tab(1, window, cx);
        }))
        .on_action(cx.listener(|this, tab: &SelectTab, window, cx| {
            let key = this
                .hub
                .read(cx)
                .tabs(cx)
                .items()
                .get(tab.0)
                .map(|t| t.key());
            if let Some(key) = key.filter(|_| this.menu.is_none()) {
                this.select_tab(&key, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &PreviousMessage, _, cx| this.step_message(-1, cx)))
        .on_action(cx.listener(|this, _: &NextMessage, _, cx| this.step_message(1, cx)))
        .on_action(cx.listener(|this, _: &StopRun, _, cx| {
            if this.menu.is_none() && this.composer_shown(cx) {
                this.composer.update(cx, |c, cx| c.stop_shortcut(cx));
            }
        }))
        .on_action(cx.listener(|this, _: &CycleModel, _, cx| {
            this.cycle(CycleValue::Model, cx);
        }))
        .on_action(cx.listener(|this, _: &CyclePermissions, _, cx| {
            this.cycle(CycleValue::Permissions, cx);
        }))
        .on_action(cx.listener(|this, _: &CycleReasoning, _, cx| {
            this.cycle(CycleValue::Reasoning, cx);
        }))
        .on_action(cx.listener(|this, _: &CycleProfile, _, cx| {
            // With nothing to cycle, Shift+Tab moves the focus back.
            if !this.cycle(CycleValue::Profile, cx) {
                cx.propagate();
            }
        }))
    }

    /// From a conversation to its branches and back.
    fn toggle_history(&mut self, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| {
            if let Some(id) = hub.active_history(cx).map(str::to_string) {
                hub.open_conversation(id, cx);
            } else if let Some(id) = hub.active_conversation(cx).map(str::to_string) {
                hub.open_history(&id, None, cx);
            }
        });
    }

    /// Escape that nothing else used: nothing to dismiss, so it ends a
    /// reading and the composer takes the focus. Views that dismiss on a key
    /// press stop it first.
    pub(super) fn escape_unused(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key != "escape" || event.keystroke.modifiers.modified() {
            return;
        }
        if let Some(player) = crate::read_aloud::player(cx) {
            player.update(cx, |player, cx| player.stop(cx));
        }
        if self.composer_shown(cx) {
            window.focus(&self.composer.focus_handle(cx), cx);
        }
    }

    /// Keys reach only what is on screen. Focus left on something that is not
    /// drawn (the composer behind another tab, the hidden editor of a rendered
    /// file) would swallow every shortcut, so the window takes it back. Checked
    /// once the frame being rendered is drawn.
    pub(super) fn reclaim_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(focused) = window.focused(cx) else {
            return;
        };
        cx.on_next_frame(window, move |this, window, cx| {
            if window.focused(cx).as_ref() == Some(&focused)
                && !this.focus_handle.contains_focused(window, cx)
            {
                window.focus(&this.focus_handle, cx);
            }
        });
    }

    /// The centre shows a conversation or a draft, with the composer.
    fn composer_shown(&self, cx: &Context<Self>) -> bool {
        matches!(
            self.hub.read(cx).tabs(cx).active(),
            Some(TabKey::Conversation(_) | TabKey::Draft(_))
        )
    }

    fn cycle(&mut self, value: CycleValue, cx: &mut Context<Self>) -> bool {
        self.menu.is_none()
            && self.composer_shown(cx)
            && self.composer.update(cx, |c, cx| c.cycle(value, cx))
    }

    /// Activates a tab and focuses what it shows.
    pub(super) fn select_tab(&mut self, key: &TabKey, window: &mut Window, cx: &mut Context<Self>) {
        self.hub.update(cx, |s, cx| s.activate_tab(key, cx));
        let handle = match key {
            TabKey::File(_) => match self.file_panes.get(key.id()) {
                Some(pane) => {
                    pane.update(cx, |p, cx| p.focus(window, cx));
                    return;
                }
                None => None,
            },
            TabKey::Settings(_) => self
                .settings_views
                .get(key.id())
                .map(|view| view.focus_handle(cx)),
            TabKey::RequestPreview(_) => self
                .preview_panes
                .get(key.id())
                .map(|pane| pane.read(cx).focus_handle(cx)),
            TabKey::Logs => self.logs_pane.as_ref().map(|pane| pane.focus_handle(cx)),
            TabKey::History(id) => self
                .history_panes
                .get(id)
                .map(|pane| pane.read(cx).focus_handle(cx)),
            TabKey::ToolCall(id) => self
                .tool_panes
                .get(id)
                .map(|pane| pane.read(cx).focus_handle(cx)),
            _ => None,
        };
        let handle = handle.unwrap_or_else(|| self.composer.focus_handle(cx));
        window.focus(&handle, cx);
    }

    /// The tab before or after the active one, wrapping around.
    fn step_tab(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            return;
        }
        let tabs = self.hub.read(cx).tabs(cx);
        let keys: Vec<TabKey> = tabs.items().iter().map(|t| t.key()).collect();
        if keys.is_empty() {
            return;
        }
        let at = tabs
            .active()
            .and_then(|active| keys.iter().position(|k| k == active))
            .unwrap_or(0);
        let next = (at as isize + delta).rem_euclid(keys.len() as isize) as usize;
        self.select_tab(&keys[next], window, cx);
    }

    fn step_message(&mut self, direction: isize, cx: &mut Context<Self>) {
        if self.menu.is_some() || !self.composer_shown(cx) {
            return;
        }
        let view = self
            .hub
            .read(cx)
            .viewed_conversation(cx)
            .and_then(|id| self.thread_views.get(id))
            .cloned();
        if let Some(view) = view {
            view.update(cx, |view, cx| view.step_message(direction, cx));
        }
    }

    /// Shows the Conversations panel and focuses its search field.
    fn search_conversations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_panel::<ConversationsPanel>(cx);
        let handle = self.conversations_panel.read(cx).search_focus(cx);
        window.focus(&handle, cx);
    }

    fn go_to_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let reveal = move |project: &str, path: &str, window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                this.reveal_in_files(project, path, window, cx)
            })
            .ok();
        };
        GoToFileDialog::open(self.hub.clone(), reveal, window, cx);
    }

    /// Shows the Search panel, searching for the selected text if it is short
    /// and on one line.
    fn search_in_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected_text(window, cx).and_then(|text| {
            let text = text.trim();
            let fits = !text.is_empty()
                && !text.contains('\n')
                && text.chars().count() <= MAX_SELECTION_QUERY;
            fits.then(|| text.to_string())
        });
        self.show_panel::<SearchPanel>(cx);
        self.search_panel
            .update(cx, |panel, cx| panel.search_for(selected, window, cx));
    }

    /// The text selected where the focus is, in the centre.
    fn selected_text(&self, window: &Window, cx: &App) -> Option<String> {
        let hub = self.hub.read(cx);
        match hub.tabs(cx).active()? {
            TabKey::File(id) => self.file_panes.get(id)?.read(cx).selected_text(window, cx),
            TabKey::GitDiff(id) => self.diff_panes.get(id)?.read(cx).selected_text(window, cx),
            TabKey::ToolCall(id) => {
                let pane = self.tool_panes.get(id)?.read(cx);
                (pane.focus_handle(cx).contains_focused(window, cx))
                    .then(|| pane.selected_text())
                    .flatten()
            }
            TabKey::LaunchOutput(id) => {
                (self.launch_panes.get(id)?.read(cx)).selected_text(window, cx)
            }
            TabKey::Command(id) => (self.command_panes.get(id)?.read(cx)).selected_text(window, cx),
            TabKey::Conversation(_) | TabKey::Draft(_) => {
                if self.composer.focus_handle(cx).contains_focused(window, cx) {
                    return self.composer.read(cx).selected_text(cx);
                }
                let view = self.thread_views.get(hub.viewed_conversation(cx)?)?;
                (view.focus_handle(cx).contains_focused(window, cx))
                    .then(|| view.read(cx).selected_text(cx))
                    .flatten()
            }
            _ => None,
        }
    }
}
