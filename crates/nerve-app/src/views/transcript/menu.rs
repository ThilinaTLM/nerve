//! The transcript's context menu (the web's `conversation-menu-model.ts` and
//! `TranscriptContextMenu.svelte`): right-click a row for Copy content,
//! Quote, Read aloud, Expand/Collapse group, Edit message, the queued prompt's actions,
//! Rewind to here, Fork from here and Copy ID. While text is selected, Copy
//! selection and Quote selection come first. Rewinding, editing and forking
//! are disabled while the conversation has stoppable work or a fork in
//! flight (`rewindLocked`).
//!
//! [`menu_model`] is pure: a [`Target`] (what was clicked, built by
//! [`target_for`]) and a [`MenuContext`] give the items. The view keeps the
//! open menu in [`MenuState`] and runs the chosen [`MenuAction`].

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, FocusHandle, Focusable, Global,
    InteractiveElement, IntoElement, MouseDownEvent, ParentElement, Pixels, Point, Styled,
    WeakEntity, Window, anchored, deferred, div, px,
};
use nerve_ui::components::{ContextMenu, MenuEntry};
use nerve_ui::phone::menu_margin;
use nerve_ui::prelude::*;
use serde_json::Value;

use super::TranscriptView;
use super::messages::{MessageIntent, quote_markdown, send};
use crate::actions::Dismiss;
use crate::hub::Hub;
use crate::read_aloud::{Content, Start};
use crate::transcript::Anchor;
use crate::transcript::notice::{Notice, NoticeActionKind};
use crate::transcript::rows::{Row, RowKey, RowKind, ToolRow, ToolStatus};
use crate::views::composer::{Composer, EditTarget};

// --- model -------------------------------------------------------------------

/// What was right-clicked (`TranscriptMenuTarget`).
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// User or assistant text. `entry` is the stored event; a draft has none.
    Message {
        text: String,
        entry: Option<Anchor>,
        user: bool,
    },
    Thinking {
        text: String,
        entry: Option<Anchor>,
    },
    Tool {
        content: String,
        /// The daemon's tool call id.
        id: Option<String>,
        /// The event rewinding keeps the call up to (its response once
        /// settled).
        anchor: Option<String>,
    },
    /// A call still being written by the model: nothing settled to act on.
    ToolDraft,
    /// A fold of several calls.
    Group {
        content: String,
        /// The last call's anchor: rewinding keeps the whole group.
        anchor: Option<String>,
        open: bool,
    },
    Queued {
        text: String,
        input_id: String,
    },
    ScheduledCompaction,
    Notice {
        content: Option<String>,
        id: Option<String>,
    },
}

/// What the menu can do.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAction {
    CopyContent(String),
    Quote(String),
    /// Quote, then record the reply.
    QuoteAndDictate(String),
    /// Reads the message from a point on.
    ReadAloud(String, Start),
    /// Reads the selected Markdown.
    ReadSelection(String),
    /// Selects the word a long press was on.
    SelectText,
    StopReading,
    ToggleGroup,
    EditMessage {
        event_id: String,
        previous_event_id: Option<String>,
        text: String,
    },
    CancelCompaction,
    ForcePushQueued,
    EditQueued(String),
    DiscardQueued(String),
    Rewind(String),
    Fork(String),
    CopyId(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub label: &'static str,
    pub icon: IconName,
    pub action: MenuAction,
    pub disabled: bool,
    pub destructive: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuLine {
    Item(MenuItem),
    Separator,
}

/// The conversation's state the menu depends on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuContext {
    /// Work is running or a fork is in flight: no rewinding, editing or
    /// forking.
    pub rewind_locked: bool,
    /// Rewind, Fork and Edit are offered (not for a read-only conversation).
    pub branching: bool,
    /// A sub-agent takes prompts only from its lead: no Edit.
    pub sub_agent: bool,
    pub read_aloud: ReadAloud,
    /// The source byte of the message's text at the pointer.
    pub at: Option<usize>,
}

/// What the menu offers about reading the message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadAloud {
    /// There is no player (the preview binaries).
    #[default]
    Hidden,
    Read,
    /// The message is being read.
    Stop,
}

fn item(label: &'static str, icon: IconName, action: MenuAction) -> MenuItem {
    MenuItem {
        label,
        icon,
        action,
        disabled: false,
        destructive: false,
    }
}

/// The menu for `target`, in the web's groups (copy, actions, metadata)
/// with separators between the non-empty ones.
pub fn menu_model(target: &Target, ctx: MenuContext) -> Vec<MenuLine> {
    // It has nothing to copy yet.
    if *target == Target::ScheduledCompaction {
        return vec![MenuLine::Item(MenuItem {
            destructive: true,
            ..item(
                "Cancel scheduled compaction",
                IconName::X,
                MenuAction::CancelCompaction,
            )
        })];
    }
    let details = details(target);
    let content = details.content.filter(|c| !c.trim().is_empty());

    let mut copy = vec![MenuItem {
        disabled: content.is_none(),
        ..item(
            "Copy content",
            IconName::Clipboard,
            MenuAction::CopyContent(content.unwrap_or_default()),
        )
    }];
    if let Some(quote) = details.quote.filter(|q| !q.trim().is_empty()) {
        copy.push(item(
            "Quote",
            IconName::TextQuote,
            MenuAction::Quote(quote_markdown(&quote)),
        ));
    }

    let mut actions = Vec::new();
    // Only stored replies: a streaming one is incomplete.
    if let Target::Message {
        text,
        entry: Some(_),
        user: false,
    } = target
    {
        match ctx.read_aloud {
            ReadAloud::Hidden => {}
            ReadAloud::Read => actions.push(MenuItem {
                disabled: text.trim().is_empty(),
                ..item(
                    "Read aloud",
                    IconName::Volume2,
                    MenuAction::ReadAloud(text.clone(), Start::Block(0)),
                )
            }),
            ReadAloud::Stop => actions.push(item(
                "Stop reading",
                IconName::Square,
                MenuAction::StopReading,
            )),
        }
        if ctx.read_aloud != ReadAloud::Hidden
            && !text.trim().is_empty()
            && let Some(at) = ctx.at
        {
            actions.push(item(
                "Read from here",
                IconName::Volume2,
                MenuAction::ReadAloud(text.clone(), Start::Source(at)),
            ));
        }
    }
    if let Target::Group { open, .. } = target {
        actions.push(if *open {
            item(
                "Collapse group",
                IconName::FoldVertical,
                MenuAction::ToggleGroup,
            )
        } else {
            item(
                "Expand group",
                IconName::UnfoldVertical,
                MenuAction::ToggleGroup,
            )
        });
    }
    if let Target::Message {
        text,
        entry: Some(entry),
        user: true,
    } = target
        && ctx.branching
        && !ctx.sub_agent
    {
        actions.push(MenuItem {
            disabled: ctx.rewind_locked,
            ..item(
                "Edit message",
                IconName::Pencil,
                MenuAction::EditMessage {
                    event_id: entry.event_id.clone(),
                    previous_event_id: entry.previous_event_id.clone(),
                    text: text.clone(),
                },
            )
        });
    }
    if let Target::Queued { input_id, .. } = target {
        actions.push(item(
            "Force push all queued prompts",
            IconName::ArrowUpToLine,
            MenuAction::ForcePushQueued,
        ));
        actions.push(item(
            "Edit prompt",
            IconName::Pencil,
            MenuAction::EditQueued(input_id.clone()),
        ));
        actions.push(MenuItem {
            destructive: true,
            ..item(
                "Discard",
                IconName::Trash2,
                MenuAction::DiscardQueued(input_id.clone()),
            )
        });
    }
    if let Some(entry) = details.entry_id.filter(|_| ctx.branching) {
        actions.push(MenuItem {
            disabled: ctx.rewind_locked,
            ..item(
                "Rewind to here",
                IconName::Undo2,
                MenuAction::Rewind(entry.clone()),
            )
        });
        actions.push(MenuItem {
            disabled: ctx.rewind_locked,
            ..item("Fork from here", IconName::GitFork, MenuAction::Fork(entry))
        });
    }

    let mut metadata = Vec::new();
    if let Some(id) = details.id {
        metadata.push(item("Copy ID", IconName::Copy, MenuAction::CopyId(id)));
    }

    let mut lines = Vec::new();
    for group in [copy, actions, metadata] {
        if group.is_empty() {
            continue;
        }
        if !lines.is_empty() {
            lines.push(MenuLine::Separator);
        }
        lines.extend(group.into_iter().map(MenuLine::Item));
    }
    lines
}

/// `lines` with Copy selection, Quote selection and, with `read`, Read
/// selection in front, for the text selected in the transcript. Quote does
/// what the whole-message Quote does, with the selection.
pub fn with_selection(
    lines: Vec<MenuLine>,
    selection: Option<String>,
    read: bool,
) -> Vec<MenuLine> {
    let Some(text) = selection.filter(|t| !t.trim().is_empty()) else {
        return lines;
    };
    let mut out = vec![
        MenuLine::Item(item(
            "Copy selection",
            IconName::Clipboard,
            MenuAction::CopyContent(text.clone()),
        )),
        MenuLine::Item(item(
            "Quote selection",
            IconName::TextQuote,
            MenuAction::Quote(quote_markdown(&text)),
        )),
        MenuLine::Item(item(
            "Quote and dictate",
            IconName::Mic,
            MenuAction::QuoteAndDictate(quote_markdown(&text)),
        )),
    ];
    if read {
        out.push(MenuLine::Item(item(
            "Read selection",
            IconName::Volume2,
            MenuAction::ReadSelection(text),
        )));
    }
    if !lines.is_empty() {
        out.push(MenuLine::Separator);
    }
    out.extend(lines);
    out
}

/// `TargetDetails`: what the items act on.
#[derive(Default)]
struct Details {
    content: Option<String>,
    quote: Option<String>,
    id: Option<String>,
    entry_id: Option<String>,
}

fn details(target: &Target) -> Details {
    match target {
        Target::Message { text, entry, .. } | Target::Thinking { text, entry } => Details {
            content: Some(text.clone()),
            quote: Some(text.clone()),
            id: entry.as_ref().map(|e| e.event_id.clone()),
            entry_id: entry.as_ref().map(|e| e.event_id.clone()),
        },
        Target::Tool {
            content,
            id,
            anchor,
        } => Details {
            content: Some(content.clone()),
            id: id.clone(),
            entry_id: anchor.clone(),
            ..Details::default()
        },
        Target::ToolDraft | Target::ScheduledCompaction => Details::default(),
        Target::Group {
            content, anchor, ..
        } => Details {
            content: Some(content.clone()),
            entry_id: anchor.clone(),
            ..Details::default()
        },
        Target::Queued { text, input_id } => Details {
            content: Some(text.clone()),
            id: Some(input_id.clone()),
            ..Details::default()
        },
        Target::Notice { content, id } => Details {
            content: content.clone(),
            id: id.clone(),
            ..Details::default()
        },
    }
}

/// `formatValue`: trimmed text, or pretty JSON.
fn format_value(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        other => serde_json::to_string_pretty(other).ok(),
    }
}

/// `joinDetails`: the non-blank parts, one per line.
fn join_details<'a>(parts: impl IntoIterator<Item = Option<&'a str>>) -> Option<String> {
    let parts: Vec<&str> = parts
        .into_iter()
        .flatten()
        .filter(|p| !p.trim().is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

/// `toolCallContent`: name, arguments, result and error of a call.
pub fn tool_content(tool: &ToolRow) -> String {
    // An open call has no projection yet: its arguments stand in.
    let args = if tool.args_preview.is_null() {
        (!tool.arguments.is_empty()).then(|| Value::Object(tool.arguments.clone()))
    } else {
        Some(tool.args_preview.clone())
    };
    let args = args.as_ref().and_then(format_value);
    let result = format_value(&tool.result_preview);
    let error = (tool.status == ToolStatus::Failed)
        .then(|| result_text(&tool.result_preview))
        .filter(|e| !e.is_empty());
    let args = args.map(|a| format!("Arguments:\n{a}"));
    let result = result.map(|r| format!("Result:\n{r}"));
    let error = error.map(|e| format!("Error:\n{e}"));
    join_details([
        Some(tool.name.as_str()),
        args.as_deref(),
        result.as_deref(),
        error.as_deref(),
    ])
    .unwrap_or_else(|| tool.name.clone())
}

/// `toolPreviewText`: the text of a result preview.
fn result_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Object(record) => {
            if let Some(content) = record.get("content").and_then(Value::as_str) {
                return content.to_string();
            }
            record
                .get("contentBlocks")
                .and_then(Value::as_array)
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                        .filter_map(|b| b.get("text").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// A notice's facts as text: what happened, the summary, the error and the
/// body sections.
pub fn notice_content(notice: &Notice) -> Option<String> {
    let mut parts = vec![
        Some(notice.status_label.as_str()),
        notice.summary.as_deref(),
        notice.error.as_deref(),
    ];
    parts.extend(notice.sections.iter().map(|s| Some(s.text.as_str())));
    join_details(parts)
}

/// The target of a row: its text, ids and the stored events it anchors to.
/// `None` for rows without a menu (the activity row).
pub fn target_for(
    row: &Row,
    anchor: &dyn Fn(&RowKey) -> Option<Anchor>,
    group_open: bool,
) -> Option<Target> {
    let tool_target = |tool: &ToolRow, key: &RowKey| {
        if tool.status == ToolStatus::Drafting {
            Target::ToolDraft
        } else {
            Target::Tool {
                content: tool_content(tool),
                id: tool.record_id.clone(),
                anchor: anchor(key).map(|a| a.event_id),
            }
        }
    };
    Some(match &row.kind {
        RowKind::User {
            text,
            queued: Some(queued),
            event_id: None,
        } => Target::Queued {
            text: text.clone(),
            input_id: queued.input_id.clone(),
        },
        RowKind::User { text, .. } => Target::Message {
            text: text.clone(),
            entry: anchor(&row.key),
            user: true,
        },
        RowKind::Text { text, .. } => Target::Message {
            text: text.clone(),
            entry: anchor(&row.key),
            user: false,
        },
        RowKind::ThinkingGroup { parts, .. } => Target::Thinking {
            text: parts.join("\n\n"),
            entry: anchor(&row.key),
        },
        RowKind::Tool(tool) => tool_target(tool, &row.key),
        RowKind::Fold(fold) => {
            let tools: Vec<(&ToolRow, &RowKey)> = fold
                .members
                .iter()
                .filter_map(|m| match &m.kind {
                    RowKind::Tool(tool) => Some((&**tool, &m.key)),
                    _ => None,
                })
                .collect();
            match tools.as_slice() {
                // A lone call is shown as itself, not as a group.
                [(tool, key)] => tool_target(tool, key),
                [] => {
                    return fold
                        .members
                        .first()
                        .and_then(|m| target_for(m, anchor, false));
                }
                _ => Target::Group {
                    content: tools
                        .iter()
                        .map(|(tool, _)| tool_content(tool))
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                    anchor: tools
                        .last()
                        .and_then(|(_, key)| anchor(key))
                        .map(|a| a.event_id),
                    open: group_open,
                },
            }
        }
        RowKind::Compaction(n)
            if n.action
                .as_ref()
                .is_some_and(|a| a.kind == NoticeActionKind::CancelCompaction) =>
        {
            Target::ScheduledCompaction
        }
        RowKind::Compaction(n) | RowKind::RunStatus(n) | RowKind::Task(n) | RowKind::System(n) => {
            Target::Notice {
                content: notice_content(n),
                id: anchor(&row.key).map(|a| a.event_id),
            }
        }
        RowKind::ToolError(message) => Target::Notice {
            content: Some(message.clone()).filter(|m| !m.trim().is_empty()),
            id: None,
        },
        _ => return None,
    })
}

// --- view ----------------------------------------------------------------------

/// Carries the menu's branching actions to the hub and the composer;
/// installed by the workspace.
#[derive(Clone)]
pub struct MenuHost {
    pub hub: Entity<Hub>,
    pub composer: WeakEntity<Composer>,
}

impl Global for MenuHost {}

pub fn install_menu_host(hub: Entity<Hub>, composer: WeakEntity<Composer>, cx: &mut App) {
    cx.set_global(MenuHost { hub, composer });
}

/// Set by a fold member's own right-click handler (inner handlers run
/// first), so the row's handler opens the member's menu instead of the
/// group's. See [`member_menu`].
#[derive(Default)]
struct MemberTarget(Option<Rc<Row>>);

impl Global for MemberTarget {}

/// Wraps a member shown inside a fold row so that right-clicking it opens
/// the member's own menu (a call's or a thought's) rather than the group's,
/// as the web's fold members do.
pub(super) fn member_menu(element: AnyElement, member: Rc<Row>) -> AnyElement {
    div()
        .w_full()
        .before_menu_gesture(move |_, _, cx| {
            cx.default_global::<MemberTarget>().0 = Some(member.clone());
        })
        .child(element)
        .into_any_element()
}

/// Opens the menu for a right-click on a row, at the pointer.
pub type OpenMenu = Rc<dyn Fn(Rc<Row>, Point<Pixels>, &mut Window, &mut App)>;

/// The open menu of a transcript view.
pub struct MenuState {
    open: Option<Open>,
    focus: FocusHandle,
    /// What had focus when the menu opened, to give it back.
    previous: Option<FocusHandle>,
}

struct Open {
    key: RowKey,
    lines: Vec<MenuLine>,
    position: Point<Pixels>,
}

impl MenuState {
    pub fn new(cx: &mut App) -> Self {
        Self {
            open: None,
            focus: cx.focus_handle(),
            previous: None,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// The handler a row runs on right-click: opens `view`'s menu for it.
pub(super) fn opener(view: WeakEntity<TranscriptView>) -> OpenMenu {
    Rc::new(move |row, position, window, cx| {
        // A fold member's own handler ran first and named itself.
        let row = cx.default_global::<MemberTarget>().0.take().unwrap_or(row);
        view.update(cx, |view, cx| view.open_menu(&row, position, window, cx))
            .ok();
    })
}

/// `element` (a whole row) opening the menu for `row` on right-click, or
/// from the keyboard (Shift+F10 or the Menu key) while focus is inside it.
pub(super) fn with_menu(element: AnyElement, row: Rc<Row>, open: &OpenMenu) -> AnyElement {
    let on_mouse = open.clone();
    let mouse_row = row.clone();
    let bounds = Rc::new(std::cell::Cell::new(gpui::Bounds::<Pixels>::default()));
    let measured = bounds.clone();
    let open = open.clone();
    div()
        .w_full()
        .on_children_prepainted(move |children, _, _| {
            if let Some(first) = children.first() {
                measured.set(*first);
            }
        })
        .on_menu_gesture(move |at: &Point<Pixels>, window, cx| {
            on_mouse(mouse_row.clone(), *at, window, cx);
            cx.stop_propagation();
        })
        .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
            if is_menu_key(&event.keystroke) {
                // Under the row's first line, where a pointer would be.
                let at = bounds.get().origin + gpui::point(px(24.), px(24.));
                open(row.clone(), at, window, cx);
                cx.stop_propagation();
            }
        })
        .child(element)
        .into_any_element()
}

/// Shift+F10 or the Menu key: the keyboard's right-click.
pub(crate) fn is_menu_key(keystroke: &gpui::Keystroke) -> bool {
    let m = &keystroke.modifiers;
    let plain = !m.control && !m.alt && !m.platform;
    plain
        && ((keystroke.key == "f10" && m.shift)
            // The Menu key, as the desktop and a browser call it.
            || matches!(keystroke.key.as_str(), "menu" | "contextmenu"))
}

impl TranscriptView {
    pub(super) fn open_menu(
        &mut self,
        row: &Row,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let conversation_id = self.conversation.read(cx).id.clone();
        let transcript = self.transcript.read(cx).transcript();
        let anchor = |key: &RowKey| transcript.anchor(key).cloned();
        let Some(mut target) = target_for(row, &anchor, self.group_open(&row.key, cx)) else {
            return;
        };
        // Copy ID on a run-status row copies the run, not the event.
        if let (Target::Notice { id, .. }, Some(run)) = (&mut target, transcript.run_id(&row.key)) {
            *id = Some(run.to_string());
        }
        let host = cx.try_global::<MenuHost>();
        let ctx = MenuContext {
            rewind_locked: host.is_some_and(|h| h.hub.read(cx).rewind_locked(&conversation_id, cx)),
            branching: host.is_some(),
            sub_agent: host.is_some_and(|h| h.hub.read(cx).is_sub_agent(&conversation_id, cx)),
            read_aloud: if self.reading.is_reading(&row.key) {
                ReadAloud::Stop
            } else if self.reading.available() {
                ReadAloud::Read
            } else {
                ReadAloud::Hidden
            },
            at: self
                .select
                .host
                .hit(position)
                .map(|hit| hit.pos)
                .filter(|pos| pos.slot == 0 && self.folded.index_of(&row.key) == Some(pos.row))
                .map(|pos| pos.at),
        };
        let mut lines = menu_model(&target, ctx);
        if self.can_select_text() {
            lines.insert(
                0,
                MenuLine::Item(item(
                    "Select text",
                    IconName::TextSelect,
                    MenuAction::SelectText,
                )),
            );
        }
        let lines = with_selection(lines, self.selected_text(cx), self.reading.available());
        if lines.is_empty() {
            return;
        }
        self.menu.open = Some(Open {
            key: row.key.clone(),
            lines,
            position,
        });
        if !self.menu.focus.contains_focused(window, cx) {
            self.menu.previous = window.focused(cx);
        }
        window.focus(&self.menu.focus, cx);
        cx.notify();
    }

    fn group_open(&self, key: &RowKey, cx: &App) -> bool {
        super::fold::is_open(key, cx)
    }

    /// "Expand/Collapse group" on a fold row.
    fn toggle_group(&mut self, key: &RowKey, _window: &mut Window, cx: &mut Context<Self>) {
        let open = super::fold::is_open(key, cx);
        super::fold::set_open(key, !open, &self.list_state, cx);
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.open.take().is_some() {
            // Back to where it was (the transcript, or the control the
            // menu was opened from with the keyboard), unless the chosen
            // item moved focus (Edit message and Rewind focus the composer).
            let previous = self.menu.previous.take();
            if self.menu.focus.contains_focused(window, cx) || window.focused(cx).is_none() {
                window.focus(previous.as_ref().unwrap_or(&self.focus), cx);
            }
            cx.notify();
        }
    }

    /// The open menu, anchored at the pointer.
    pub(super) fn menu_overlay(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.menu.open.as_ref()?;
        let conversation_id = self.conversation.read(cx).id.clone();
        let view = cx.weak_entity();
        let entries = open
            .lines
            .iter()
            .map(|line| match line {
                MenuLine::Separator => MenuEntry::Separator,
                MenuLine::Item(item) => {
                    let action = item.action.clone();
                    let conversation = conversation_id.clone();
                    let key = open.key.clone();
                    let view = view.clone();
                    let entry = MenuEntry::item(item.label, move |window, cx| {
                        let read = |content, cx: &mut App| {
                            view.update(cx, |view, cx| view.read_aloud(key.clone(), content, cx))
                                .ok();
                        };
                        match &action {
                            MenuAction::ToggleGroup => {
                                view.update(cx, |view, cx| view.toggle_group(&key, window, cx))
                                    .ok();
                            }
                            MenuAction::ReadAloud(text, start) => read(
                                Content::Markdown {
                                    text: text.clone(),
                                    start: *start,
                                },
                                cx,
                            ),
                            MenuAction::ReadSelection(text) => {
                                read(Content::Selection(text.clone()), cx)
                            }
                            MenuAction::SelectText => {
                                view.update(cx, |view, cx| view.select_text(cx)).ok();
                            }
                            MenuAction::StopReading => {
                                view.update(cx, |view, cx| view.stop_reading(cx)).ok();
                            }
                            action => perform(action, &conversation, window, cx),
                        }
                    })
                    .icon(item.icon)
                    .disabled(item.disabled);
                    if item.destructive {
                        entry.destructive()
                    } else {
                        entry
                    }
                }
            })
            .collect();
        Some(
            deferred(
                anchored()
                    .position(open.position)
                    .snap_to_window_with_margin(gpui::Edges::all(menu_margin(window)))
                    .child(
                        div()
                            .track_focus(&self.menu.focus)
                            .on_action(cx.listener(|view, _: &Dismiss, window, cx| {
                                view.close_menu(window, cx)
                            }))
                            .on_mouse_down_out(cx.listener(
                                |view, _: &MouseDownEvent, window, cx| view.close_menu(window, cx),
                            ))
                            .child(
                                ContextMenu::new("transcript-menu", entries)
                                    .aria_label("Transcript actions")
                                    .focus_first()
                                    .on_dismiss(move |window, cx| {
                                        view.update(cx, |view, cx| view.close_menu(window, cx))
                                            .ok();
                                    }),
                            ),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

fn perform(action: &MenuAction, conversation_id: &str, window: &mut Window, cx: &mut App) {
    let host = cx.try_global::<MenuHost>().cloned();
    match action {
        MenuAction::CopyContent(text) | MenuAction::CopyId(text) => {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
        }
        MenuAction::Quote(quoted) => send(MessageIntent::Quote(quoted.clone()), window, cx),
        MenuAction::QuoteAndDictate(quoted) => {
            send(MessageIntent::QuoteAndDictate(quoted.clone()), window, cx)
        }
        // Handled by the view, which owns the fold state and the reading.
        MenuAction::ToggleGroup
        | MenuAction::ReadAloud(..)
        | MenuAction::ReadSelection(_)
        | MenuAction::SelectText
        | MenuAction::StopReading => {}
        MenuAction::CancelCompaction => send(MessageIntent::CancelCompaction, window, cx),
        MenuAction::ForcePushQueued => send(MessageIntent::ForcePushQueued, window, cx),
        MenuAction::EditQueued(input_id) => send(
            MessageIntent::EditQueued {
                input_id: input_id.clone(),
            },
            window,
            cx,
        ),
        MenuAction::DiscardQueued(input_id) => send(
            MessageIntent::DiscardQueued {
                input_id: input_id.clone(),
            },
            window,
            cx,
        ),
        MenuAction::Rewind(event_id) => {
            let Some(host) = host else { return };
            host.hub.update(cx, |hub, cx| {
                hub.select_head(conversation_id.to_string(), Some(event_id.clone()), cx)
            });
            if let Some(composer) = host.composer.upgrade() {
                window.focus(&composer.focus_handle(cx), cx);
            }
        }
        MenuAction::Fork(event_id) => {
            let Some(host) = host else { return };
            host.hub.update(cx, |hub, cx| {
                hub.fork(conversation_id.to_string(), event_id.clone(), cx)
            });
        }
        MenuAction::EditMessage {
            event_id,
            previous_event_id,
            text,
        } => {
            let Some(composer) = host.and_then(|h| h.composer.upgrade()) else {
                return;
            };
            let target = EditTarget {
                conversation_id: conversation_id.to_string(),
                event_id: event_id.clone(),
                previous_event_id: previous_event_id.clone(),
                text: text.clone(),
            };
            composer.update(cx, |composer, cx| composer.edit_message(target, window, cx));
        }
    }
}

#[cfg(test)]
#[path = "tests/menu.rs"]
mod tests;
