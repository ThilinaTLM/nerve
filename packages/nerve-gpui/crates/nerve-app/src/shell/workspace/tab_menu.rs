//! The centre tabs' context menu: the items per kind, grouped as the web's
//! `EditorTabStripHost` `tabMenu` (content, close, arrange, utilities). The
//! pure model below is unit-tested; [`entries`] turns it into menu entries
//! wired to the workspace, hub and panes.

use std::path::Path;

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Edges, Entity, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Subscription, Window, anchored, deferred, div, px,
};
use nerve_client::contracts::ConversationUpdateParamsPatch;
use nerve_ui::components::MenuEntry;
use nerve_ui::{Elevation, IconName, StyledExt as _};

use super::Workspace;
use crate::conversation_list::plain_title;
use crate::panels::conversation_dialogs::{RenameEvent, RenameForm};
use crate::shell::dock::DockSide;
use crate::tabs::{Tab, TabKey};

/// What a tab menu item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabMenuAction {
    Refresh,
    Rename,
    TogglePin,
    ToggleDone,
    CopyPath,
    CopyRelativePath,
    RevealInFiles,
    ToggleWrap,
    KeepOpen,
    CopyId,
    ClosePane,
    CloseOthers,
    CloseRight,
    CloseLeft,
    MoveLeft,
    MoveRight,
}

/// One row of the menu, before it is wired to an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabMenuItem {
    Item {
        label: &'static str,
        action: TabMenuAction,
        icon: Option<IconName>,
        disabled: bool,
        shortcut: Option<&'static str>,
        /// `Some` draws the row as a checkbox in that state.
        checked: Option<bool>,
    },
    Separator,
}

/// What the menu offers for the tab, as far as it depends on state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabMenuKind {
    Conversation {
        pinned: bool,
        done: bool,
    },
    ToolCall {
        preview: bool,
    },
    File {
        preview: bool,
        wrap: bool,
        has_relative_path: bool,
        has_absolute_path: bool,
    },
    /// A tab whose content can be reloaded (launch, command, diff, PR,
    /// comparison).
    Refreshable,
    /// Nothing to reload (a draft, a diagram opened from a message).
    Static,
}

/// Key hints in the platform's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcuts {
    pub close: &'static str,
    pub close_others: &'static str,
    pub refresh: &'static str,
}

impl Shortcuts {
    pub fn for_platform(mac: bool) -> Self {
        if mac {
            Self {
                close: "⌘W",
                close_others: "⇧⌘W",
                refresh: "⌘R",
            }
        } else {
            Self {
                close: "Ctrl+W",
                close_others: "Ctrl+Shift+W",
                refresh: "Ctrl+R",
            }
        }
    }
}

fn item(
    label: &'static str,
    action: TabMenuAction,
    icon: Option<IconName>,
    disabled: bool,
    shortcut: Option<&'static str>,
) -> TabMenuItem {
    TabMenuItem::Item {
        label,
        action,
        icon,
        disabled,
        shortcut,
        checked: None,
    }
}

/// The menu of the tab at `index` of `count`, in the web's groups and order.
pub fn menu(
    kind: &TabMenuKind,
    index: usize,
    count: usize,
    shortcuts: &Shortcuts,
) -> Vec<TabMenuItem> {
    let has_left = index > 0;
    let has_right = index + 1 < count;

    let mut content: Vec<TabMenuItem> = Vec::new();
    match kind {
        TabMenuKind::Conversation { pinned, done } => {
            content.push(item(
                "Rename",
                TabMenuAction::Rename,
                Some(IconName::NotebookPen),
                false,
                None,
            ));
            content.push(item(
                if *pinned { "Unpin" } else { "Pin" },
                TabMenuAction::TogglePin,
                Some(if *pinned {
                    IconName::PinOff
                } else {
                    IconName::Pin
                }),
                false,
                None,
            ));
            content.push(item(
                if *done { "Reopen" } else { "Mark done" },
                TabMenuAction::ToggleDone,
                Some(if *done {
                    IconName::RotateCcw
                } else {
                    IconName::CircleCheck
                }),
                false,
                None,
            ));
        }
        TabMenuKind::File {
            preview,
            wrap,
            has_relative_path,
            has_absolute_path,
        } => {
            if *preview {
                content.push(item(
                    "Keep open",
                    TabMenuAction::KeepOpen,
                    Some(IconName::Pin),
                    false,
                    None,
                ));
            }
            content.push(item(
                "Copy path",
                TabMenuAction::CopyPath,
                Some(IconName::Copy),
                !has_absolute_path,
                None,
            ));
            content.push(item(
                "Copy relative path",
                TabMenuAction::CopyRelativePath,
                Some(IconName::Copy),
                !has_relative_path,
                None,
            ));
            content.push(item(
                "Reveal in Files",
                TabMenuAction::RevealInFiles,
                Some(IconName::Locate),
                !has_relative_path,
                None,
            ));
            content.push(TabMenuItem::Item {
                label: "Wrap long lines",
                action: TabMenuAction::ToggleWrap,
                icon: None,
                disabled: false,
                shortcut: None,
                checked: Some(*wrap),
            });
        }
        TabMenuKind::ToolCall { preview: true } => content.push(item(
            "Keep open",
            TabMenuAction::KeepOpen,
            Some(IconName::Pin),
            false,
            None,
        )),
        TabMenuKind::ToolCall { preview: false }
        | TabMenuKind::Refreshable
        | TabMenuKind::Static => {}
    }

    let close = vec![
        item(
            "Close pane",
            TabMenuAction::ClosePane,
            Some(IconName::X),
            false,
            Some(shortcuts.close),
        ),
        item(
            "Close others",
            TabMenuAction::CloseOthers,
            Some(IconName::X),
            count <= 1,
            Some(shortcuts.close_others),
        ),
        item(
            "Close to the right",
            TabMenuAction::CloseRight,
            Some(IconName::X),
            !has_right,
            None,
        ),
        item(
            "Close to the left",
            TabMenuAction::CloseLeft,
            Some(IconName::X),
            !has_left,
            None,
        ),
    ];
    let arrange = vec![
        item(
            "Move left",
            TabMenuAction::MoveLeft,
            Some(IconName::ArrowLeft),
            !has_left,
            None,
        ),
        item(
            "Move right",
            TabMenuAction::MoveRight,
            Some(IconName::ArrowRight),
            !has_right,
            None,
        ),
    ];
    let mut utilities = vec![item(
        "Refresh",
        TabMenuAction::Refresh,
        Some(IconName::RefreshCw),
        matches!(kind, TabMenuKind::Static),
        Some(shortcuts.refresh),
    )];
    if matches!(kind, TabMenuKind::Conversation { .. }) {
        utilities.push(item(
            "Copy ID",
            TabMenuAction::CopyId,
            Some(IconName::Copy),
            false,
            None,
        ));
    }

    let mut out = Vec::new();
    for group in [content, close, arrange, utilities] {
        if group.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(TabMenuItem::Separator);
        }
        out.extend(group);
    }
    out
}

/// The rename popover opened from a conversation tab.
pub(super) struct TabRename {
    form: Entity<RenameForm>,
    anchor: Point<Pixels>,
    _subscription: Subscription,
}

#[derive(Clone)]
struct ConversationInfo {
    id: String,
    title: String,
    pinned: bool,
    done: bool,
}

#[derive(Clone)]
struct FileInfo {
    project_id: String,
    path: String,
    absolute: Option<String>,
    relative: Option<String>,
}

/// The tab menu's entries for `key`, at the pointer `anchor`.
pub(super) fn entries(
    workspace: &Workspace,
    key: &TabKey,
    anchor: Point<Pixels>,
    cx: &mut Context<Workspace>,
) -> Option<Vec<MenuEntry>> {
    let hub = workspace.hub.clone();
    let (kind, index, count, conversation, file) = {
        let s = hub.read(cx);
        let items = s.tabs(cx).items();
        let index = items.iter().position(|tab| &tab.key() == key)?;
        let count = items.len();
        match &items[index] {
            Tab::Conversation(id) => {
                let summary = s.summary(id, cx);
                let pinned = summary.is_some_and(|c| c.pinned_at.is_some());
                let done = summary.is_some_and(|c| c.completed_at.is_some());
                (
                    TabMenuKind::Conversation { pinned, done },
                    index,
                    count,
                    Some(ConversationInfo {
                        id: id.clone(),
                        title: summary.map(|c| c.title.clone()).unwrap_or_default(),
                        pinned,
                        done,
                    }),
                    None,
                )
            }
            Tab::File(file) => {
                let relative = !Path::new(&file.path).is_absolute();
                let absolute = if relative {
                    s.project(&file.project_id, cx).map(|project| {
                        Path::new(&project.directory)
                            .join(&file.path)
                            .to_string_lossy()
                            .into_owned()
                    })
                } else {
                    Some(file.path.clone())
                };
                let wrap = workspace
                    .file_panes
                    .get(key.id())
                    .map(|pane| pane.read(cx).wrap_lines(cx))
                    .unwrap_or_else(|| {
                        crate::files::editor_prefs::EditorPrefs::load(cx).wrap_lines
                    });
                (
                    TabMenuKind::File {
                        preview: file.preview,
                        wrap,
                        has_relative_path: relative,
                        has_absolute_path: absolute.is_some(),
                    },
                    index,
                    count,
                    None,
                    Some(FileInfo {
                        project_id: file.project_id.clone(),
                        path: file.path.clone(),
                        absolute,
                        relative: relative.then(|| file.path.clone()),
                    }),
                )
            }
            Tab::ToolCall(call) => (
                TabMenuKind::ToolCall {
                    preview: call.preview,
                },
                index,
                count,
                None,
                None,
            ),
            Tab::Draft(_) | Tab::Diagram(_) | Tab::RequestPreview(_) | Tab::Settings(_) => {
                (TabMenuKind::Static, index, count, None, None)
            }
            Tab::LaunchOutput(_)
            | Tab::Command(_)
            | Tab::GitDiff(_)
            | Tab::PullRequest(_)
            | Tab::Compare(_) => (TabMenuKind::Refreshable, index, count, None, None),
        }
    };

    let shortcuts = Shortcuts::for_platform(cfg!(target_os = "macos"));
    let items = menu(&kind, index, count, &shortcuts);
    let this = cx.entity().downgrade();
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let TabMenuItem::Item {
            label,
            action,
            icon,
            disabled,
            shortcut,
            checked,
        } = item
        else {
            entries.push(MenuEntry::Separator);
            continue;
        };
        let this = this.clone();
        let hub = hub.clone();
        let key = key.clone();
        let conversation = conversation.clone();
        let file = file.clone();
        let handler = move |window: &mut Window, cx: &mut App| match action {
            TabMenuAction::Refresh => {
                let key = key.clone();
                let this = this.clone();
                let _ = this.update(cx, |workspace, cx| workspace.refresh_tab(&key, window, cx));
            }
            TabMenuAction::Rename => {
                if let Some(conv) = &conversation {
                    let id = conv.id.clone();
                    let title = plain_title(&conv.title);
                    let this = this.clone();
                    let _ = this.update(cx, |workspace, cx| {
                        workspace.start_tab_rename(id, &title, anchor, window, cx)
                    });
                }
            }
            TabMenuAction::TogglePin => {
                if let Some(conv) = &conversation {
                    let id = conv.id.clone();
                    let pinned = !conv.pinned;
                    hub.update(cx, |hub, cx| {
                        hub.update_conversation(
                            id,
                            ConversationUpdateParamsPatch {
                                pinned: Some(pinned),
                                ..Default::default()
                            },
                            cx,
                        )
                    });
                }
            }
            TabMenuAction::ToggleDone => {
                if let Some(conv) = &conversation {
                    let id = conv.id.clone();
                    let completed = !conv.done;
                    hub.update(cx, |hub, cx| {
                        hub.update_conversation(
                            id,
                            ConversationUpdateParamsPatch {
                                completed: Some(completed),
                                ..Default::default()
                            },
                            cx,
                        )
                    });
                }
            }
            TabMenuAction::CopyPath => {
                if let Some(path) = file.as_ref().and_then(|file| file.absolute.clone()) {
                    cx.write_to_clipboard(ClipboardItem::new_string(path));
                }
            }
            TabMenuAction::CopyRelativePath => {
                if let Some(path) = file.as_ref().and_then(|file| file.relative.clone()) {
                    cx.write_to_clipboard(ClipboardItem::new_string(path));
                }
            }
            TabMenuAction::RevealInFiles => {
                if let Some(file) = &file {
                    let (project_id, path) = (file.project_id.clone(), file.path.clone());
                    let this = this.clone();
                    let _ = this.update(cx, |workspace, cx| {
                        workspace.reveal_in_files(&project_id, &path, window, cx)
                    });
                }
            }
            TabMenuAction::KeepOpen => {
                let key = key.clone();
                hub.update(cx, |s, cx| s.keep_tab(&key, cx));
            }
            TabMenuAction::ToggleWrap => {
                let key = key.clone();
                let this = this.clone();
                let _ = this.update(cx, |workspace, cx| {
                    workspace.toggle_file_wrap(&key, window, cx)
                });
            }
            TabMenuAction::CopyId => {
                if let Some(conv) = &conversation {
                    cx.write_to_clipboard(ClipboardItem::new_string(conv.id.clone()));
                }
            }
            TabMenuAction::ClosePane => {
                let key = key.clone();
                hub.update(cx, |hub, cx| hub.close_tab(&key, cx));
            }
            TabMenuAction::CloseOthers => {
                let key = key.clone();
                hub.update(cx, |hub, cx| hub.close_other_tabs(&key, cx));
            }
            TabMenuAction::CloseRight => {
                let key = key.clone();
                hub.update(cx, |hub, cx| hub.close_tabs_right_of(&key, cx));
            }
            TabMenuAction::CloseLeft => {
                let key = key.clone();
                hub.update(cx, |hub, cx| hub.close_tabs_left_of(&key, cx));
            }
            TabMenuAction::MoveLeft => {
                let key = key.clone();
                hub.update(cx, |hub, cx| hub.shift_tab(&key, -1, cx));
            }
            TabMenuAction::MoveRight => {
                let key = key.clone();
                hub.update(cx, |hub, cx| hub.shift_tab(&key, 1, cx));
            }
        };
        let mut entry = MenuEntry::item(label, handler);
        if let Some(icon) = icon {
            entry = entry.icon(icon);
        }
        entry = entry.disabled(disabled);
        if let Some(checked) = checked {
            entry = entry.checked(checked);
        }
        if let Some(shortcut) = shortcut {
            entry = entry.shortcut(shortcut);
        }
        entries.push(entry);
    }
    Some(entries)
}

impl Workspace {
    /// Opens the rename popover for a conversation tab.
    pub(super) fn start_tab_rename(
        &mut self,
        conversation_id: String,
        title: &str,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = cx.new(|cx| RenameForm::new(title, window, cx));
        let subscription = cx.subscribe(&form, move |workspace, _, event: &RenameEvent, cx| {
            if let RenameEvent::Save(title) = event {
                let id = conversation_id.clone();
                let patch = ConversationUpdateParamsPatch {
                    title: Some(title.clone()),
                    ..Default::default()
                };
                workspace
                    .hub
                    .update(cx, |hub, cx| hub.update_conversation(id, patch, cx));
            }
            workspace.tab_rename = None;
            cx.notify();
        });
        self.tab_rename = Some(TabRename {
            form,
            anchor,
            _subscription: subscription,
        });
        self.menu = None;
        cx.notify();
    }

    /// The rename popover under the tab that asked for it.
    pub(super) fn tab_rename_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rename = self.tab_rename.as_ref()?;
        Some(
            deferred(
                anchored()
                    .position(rename.anchor)
                    .snap_to_window_with_margin(Edges::all(px(8.)))
                    .child(
                        div()
                            .occlude()
                            .elevation(Elevation::Elevated, cx)
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                this.tab_rename = None;
                                cx.notify();
                            }))
                            .child(rename.form.clone()),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// Reloads a tab's content (the tab menu's Refresh and ⌘R).
    pub(super) fn refresh_tab(
        &mut self,
        key: &TabKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match key {
            TabKey::Conversation(id) => {
                let id = id.clone();
                self.hub
                    .update(cx, |hub, cx| hub.refresh_conversation(&id, cx));
            }
            TabKey::File(_) => {
                if let Some(pane) = self.file_panes.get(key.id()).cloned() {
                    pane.update(cx, |pane, cx| pane.refresh(window, cx));
                }
            }
            TabKey::GitDiff(_) => {
                if let Some(pane) = self.diff_panes.get(key.id()).cloned() {
                    pane.update(cx, |pane, cx| pane.refresh(cx));
                }
            }
            TabKey::PullRequest(_) => {
                if let Some(pane) = self.pr_panes.get(key.id()).cloned() {
                    pane.update(cx, |pane, cx| pane.refresh(cx));
                }
            }
            TabKey::LaunchOutput(_) => {
                if let Some(pane) = self.launch_panes.get(key.id()).cloned() {
                    pane.update(cx, |pane, cx| pane.refresh(cx));
                }
            }
            TabKey::Command(_) => {
                if let Some(pane) = self.command_panes.get(key.id()).cloned() {
                    pane.update(cx, |pane, cx| pane.refresh(cx));
                }
            }
            TabKey::Compare(_) => {
                if let Some(pane) = self.links.compare_panes.get(key.id()).cloned() {
                    pane.update(cx, |pane, cx| pane.refresh(cx));
                }
            }
            TabKey::Draft(_)
            | TabKey::Diagram(_)
            | TabKey::RequestPreview(_)
            | TabKey::ToolCall(_)
            | TabKey::Settings(_) => {}
        }
    }

    /// Flips soft wrap for a file tab.
    pub(super) fn toggle_file_wrap(
        &mut self,
        key: &TabKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pane) = self.file_panes.get(key.id()).cloned() {
            pane.update(cx, |pane, cx| pane.toggle_wrap_lines(window, cx));
        } else {
            let wrap = !crate::files::editor_prefs::EditorPrefs::load(cx).wrap_lines;
            crate::files::editor_prefs::EditorPrefs::set_wrap_lines(cx, wrap);
            cx.notify();
        }
    }

    /// Shows the Files panel and reveals a project-relative file in it.
    pub(super) fn reveal_in_files(
        &mut self,
        project_id: &str,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.hub.read(cx).selected_project(cx) != Some(project_id) {
            return;
        }
        let side = self.layout.side_of("files").unwrap_or(DockSide::Left);
        self.update_layout(cx, |layout| {
            if layout.side_of("files").is_none() {
                layout.move_panel("files", DockSide::Left, None);
            } else {
                let dock = layout.dock_mut(side);
                dock.open = true;
                dock.active = Some("files".to_string());
            }
        });
        if self.compact {
            self.drawer = Some(side);
            cx.notify();
        }
        self.files_panel
            .update(cx, |panel, cx| panel.reveal(path, window, cx));
    }

    /// ⌘R: reloads the active tab.
    pub(super) fn refresh_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = self.hub.read(cx).tabs(cx).active().cloned() {
            self.refresh_tab(&key, window, cx);
        }
    }

    /// ⇧⌘W: closes every tab except the active one.
    pub(super) fn close_other_active_tabs(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.hub.read(cx).tabs(cx).active().cloned() {
            self.hub
                .update(cx, |hub, cx| hub.close_other_tabs(&key, cx));
        }
    }
}

#[cfg(test)]
#[path = "tests/tab_menu.rs"]
mod tests;
