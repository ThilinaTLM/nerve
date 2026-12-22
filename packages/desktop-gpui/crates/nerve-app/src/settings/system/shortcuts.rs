//! About › Shortcuts: the keys this client binds, read from the live keymap so
//! the list cannot show a key that does nothing. Text movement, selection and
//! list arrows are left out.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement, IntoElement, Keystroke,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    div, rems,
};
use nerve_ui::TextArea;
use nerve_ui::components::{EmptyState, SearchField, SettingsSection};
use nerve_ui::prelude::*;

/// (group, [(action, what it does)])
type Group = (&'static str, &'static [(&'static str, &'static str)]);

const GROUPS: &[Group] = &[
    (
        "General",
        &[
            ("nerve::NewConversation", "New conversation"),
            ("nerve::FocusComposer", "Focus the composer"),
            ("nerve::CloseTab", "Close the tab"),
            ("nerve::CloseOtherTabs", "Close the other tabs"),
            ("nerve::RefreshTab", "Refresh the tab"),
            ("nerve::ToggleLeftDock", "Show or hide the left dock"),
            ("nerve::ToggleRightDock", "Show or hide the right dock"),
            ("nerve::ZoomIn", "Zoom in"),
            ("nerve::ZoomOut", "Zoom out"),
            ("nerve::ZoomReset", "Reset zoom"),
            ("nerve::FocusNext", "Focus the next control"),
            ("nerve::FocusPrevious", "Focus the previous control"),
            ("nerve::Dismiss", "Dismiss"),
            ("nerve::Quit", "Quit"),
        ],
    ),
    (
        "Composer and text fields",
        &[
            ("text_area::Submit", "Send or confirm"),
            (
                "text_area::ForceSubmit",
                "Send (also from a multi-line field)",
            ),
            ("text_area::Newline", "New line"),
            ("prompt_editor::ToggleDictation", "Start or stop dictation"),
            ("text_area::Undo", "Undo"),
            ("text_area::Redo", "Redo"),
        ],
    ),
    (
        "File editor",
        &[
            ("code_editor::Save", "Save"),
            ("code_editor::Find", "Find"),
            ("code_editor::Replace", "Replace"),
            ("code_editor::GoToLine", "Go to line"),
            ("code_editor::ToggleComment", "Toggle comment"),
            (
                "code_editor::SelectNextOccurrence",
                "Select the next occurrence",
            ),
            (
                "code_editor::SelectAllOccurrences",
                "Select all occurrences",
            ),
            ("code_editor::Fold", "Fold"),
            ("code_editor::Unfold", "Unfold"),
            ("code_editor::FoldAll", "Fold all"),
            ("code_editor::UnfoldAll", "Unfold all"),
        ],
    ),
    (
        "Lists and trees",
        &[
            ("tree_view::Confirm", "Open the row"),
            ("tree_view::ConfirmSecondary", "Open the row the other way"),
            ("tree_view::SelectAll", "Select all rows"),
            ("tree_view::ToggleMark", "Mark or unmark the row"),
            ("tree_view::ClearSelection", "Clear the marked rows"),
            (
                "tree_view::ExpandRecursive",
                "Expand everything under the row",
            ),
            (
                "tree_view::CollapseRecursive",
                "Collapse everything under the row",
            ),
            (
                "tree_view::ExpandSiblings",
                "Expand the rows beside this one",
            ),
            ("tree_view::ShowContextMenu", "Show the context menu"),
            ("tree_view::ReorderUp", "Move the row up"),
            ("tree_view::ReorderDown", "Move the row down"),
            ("tree_view::ReorderIn", "Move the row into the one above"),
            ("tree_view::ReorderOut", "Move the row out"),
        ],
    ),
    (
        "Files panel",
        &[
            ("files_panel::RenameEntry", "Rename"),
            ("files_panel::TrashEntries", "Move to trash"),
            ("files_panel::CutEntries", "Cut"),
            ("files_panel::CopyEntries", "Copy"),
            ("files_panel::PasteEntries", "Paste"),
            ("files_panel::DuplicateEntries", "Duplicate"),
        ],
    ),
    (
        "Git panel",
        &[
            ("git_panel::StageSelection", "Stage"),
            ("git_panel::UnstageSelection", "Unstage"),
            ("git_panel::DiscardSelection", "Discard changes"),
        ],
    ),
    (
        "Launches panel",
        &[
            ("launches_panel::RenameSelectedFolder", "Rename the folder"),
            ("launches_panel::DeleteSelection", "Delete"),
        ],
    ),
    (
        "PDF viewer",
        &[
            ("pdf_view::ZoomIn", "Zoom in"),
            ("pdf_view::ZoomOut", "Zoom out"),
            ("pdf_view::ZoomActual", "Actual size"),
            ("pdf_view::GoToPage", "Go to page"),
            ("pdf_view::Find", "Find"),
            ("pdf_view::FindNext", "Find next"),
            ("pdf_view::FindPrevious", "Find previous"),
        ],
    ),
    (
        "Dialogs",
        &[
            ("modal::Cancel", "Close"),
            ("modal::FocusNextInModal", "Focus the next control"),
            ("modal::FocusPreviousInModal", "Focus the previous control"),
        ],
    ),
];

/// `Ctrl+Shift+W`, or `⇧⌘W` on a Mac.
fn key_label(key: &Keystroke, mac: bool) -> String {
    let m = key.modifiers;
    let name = match key.key.as_str() {
        "escape" => "Esc".into(),
        "pageup" => "Page Up".into(),
        "pagedown" => "Page Down".into(),
        other if other.chars().count() == 1 => other.to_uppercase(),
        other => {
            let mut chars = other.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        }
    };
    let held = if mac {
        [
            (m.control, "⌃"),
            (m.alt, "⌥"),
            (m.shift, "⇧"),
            (m.platform, "⌘"),
        ]
    } else {
        [
            (m.control, "Ctrl+"),
            (m.alt, "Alt+"),
            (m.shift, "Shift+"),
            (m.platform, "Super+"),
        ]
    };
    held.into_iter()
        .filter_map(|(on, label)| on.then_some(label))
        .chain([name.as_str()])
        .collect()
}

/// The keys bound to each action name, each combination once.
fn bound_keys(action: &str, cx: &App) -> Vec<String> {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut keys: Vec<String> = Vec::new();
    for binding in keymap.bindings().filter(|b| b.action().name() == action) {
        let label = binding
            .keystrokes()
            .iter()
            .map(|k| key_label(k.inner(), cfg!(target_os = "macos")))
            .collect::<Vec<_>>()
            .join(" ");
        if !keys.contains(&label) {
            keys.push(label);
        }
    }
    keys
}

pub struct Shortcuts {
    search: Entity<TextArea>,
    _subscription: Subscription,
}

impl Shortcuts {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Bound on first use otherwise.
        crate::views::prompt_editor::bind_keys(cx);
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Search shortcuts")
        });
        let subscription = cx.observe(&search, |_, _, cx| cx.notify());
        Self {
            search,
            _subscription: subscription,
        }
    }

    pub fn blocks(&mut self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let query = self.search.read(cx).text().trim().to_lowercase();
        let muted = cx.theme().colors.text.muted;
        let border = cx.theme().colors.border.default;
        let mut blocks = vec![(
            "",
            div()
                .w(rems(20.))
                .max_w_full()
                .child(SearchField::new(&self.search))
                .into_any_element(),
        )];
        let mut found = false;
        for (ix, (group, actions)) in GROUPS.iter().enumerate() {
            let rows: Vec<AnyElement> = actions
                .iter()
                .filter_map(|(action, label)| {
                    let keys = bound_keys(action, cx);
                    let wanted = query.is_empty()
                        || format!("{group} {label} {}", keys.join(" "))
                            .to_lowercase()
                            .contains(&query);
                    if keys.is_empty() || !wanted {
                        return None;
                    }
                    let name = SharedString::from(format!("{label}: {}", keys.join(" or ")));
                    Some(
                        div()
                            .id(*action)
                            .role(Role::ListItem)
                            .aria_label(name)
                            .h_flex()
                            .flex_wrap()
                            .justify_between()
                            .gap_x_3()
                            .gap_y_1()
                            .px_3()
                            .py_1p5()
                            .child(*label)
                            .child(div().h_flex().flex_wrap().gap_1().children(
                                keys.into_iter().map(|key| {
                                    div()
                                        .px_1p5()
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(border)
                                        .text_role(TextRole::Caption)
                                        .text_color(muted)
                                        .font_mono()
                                        .child(key)
                                }),
                            ))
                            .into_any_element(),
                    )
                })
                .collect();
            if rows.is_empty() {
                continue;
            }
            found = true;
            blocks.push((
                "",
                SettingsSection::new(("shortcut-group", ix), *group)
                    .divided()
                    .rows(rows)
                    .into_any_element(),
            ));
        }
        if !found {
            blocks.push((
                "",
                EmptyState::new("No shortcuts match", "")
                    .card()
                    .into_any_element(),
            ));
        }
        blocks
    }
}

#[cfg(test)]
#[path = "tests/shortcuts.rs"]
mod tests;
