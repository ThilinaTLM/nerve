//! App-wide actions and their key bindings.

use gpui::{App, KeyBinding, actions};
use nerve_ui::secondary;

actions!(
    nerve,
    [
        Quit,
        NewConversation,
        FocusComposer,
        CloseTab,
        ToggleLeftDock,
        ToggleRightDock,
        ToggleBottomDock,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        FocusNext,
        FocusPrevious,
        Dismiss,
    ]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(secondary!("q"), Quit, None),
        KeyBinding::new(secondary!("n"), NewConversation, None),
        KeyBinding::new(secondary!("l"), FocusComposer, None),
        KeyBinding::new(secondary!("w"), CloseTab, Some("Workspace")),
        KeyBinding::new(secondary!("b"), ToggleLeftDock, Some("Workspace")),
        KeyBinding::new(secondary!("alt-b"), ToggleRightDock, Some("Workspace")),
        KeyBinding::new(secondary!("j"), ToggleBottomDock, Some("Workspace")),
        KeyBinding::new(secondary!("="), ZoomIn, Some("Workspace")),
        KeyBinding::new(secondary!("+"), ZoomIn, Some("Workspace")),
        KeyBinding::new(secondary!("-"), ZoomOut, Some("Workspace")),
        KeyBinding::new(secondary!("0"), ZoomReset, Some("Workspace")),
        KeyBinding::new("tab", FocusNext, Some("Workspace")),
        KeyBinding::new("shift-tab", FocusPrevious, Some("Workspace")),
        KeyBinding::new("escape", Dismiss, Some("Workspace")),
    ]);
}
