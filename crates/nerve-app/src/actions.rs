//! App-wide actions and their key bindings (the web's command registry).

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke, SharedString, actions};
use nerve_ui::platform::Platform;
use nerve_ui::secondary;

actions!(
    nerve,
    [
        Quit,
        NewConversation,
        NewConversationFromProject,
        OpenFolder,
        SearchConversations,
        GoToFile,
        RevealFile,
        SearchInFiles,
        FocusComposer,
        CloseTab,
        CloseOtherTabs,
        RefreshTab,
        PreviousTab,
        NextTab,
        PreviousMessage,
        NextMessage,
        ToggleHistory,
        StopRun,
        CycleProfile,
        CycleModel,
        CyclePermissions,
        CycleReasoning,
        ToggleLeftDock,
        ToggleRightDock,
        ToggleBottomDock,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        FocusNext,
        FocusPrevious,
        Dismiss,
        OpenSettings,
        OpenAbout,
        HideApp,
        HideOtherApps,
        ShowAllApps,
        MinimizeWindow,
        ZoomWindow,
        ToggleFullScreen,
        CloseWindow,
    ]
);

/// Shows the centre tab at this position (0 is the first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Action)]
#[action(namespace = nerve, no_json)]
pub struct SelectTab(pub usize);

/// Outside dialogs and popovers, which keep the keys to themselves.
const PAGE: &str = "Workspace && !Modal && !NervePopover";
/// Not while the file editor has the focus: there the keys edit.
const NOT_EDITOR: &str = "Workspace && !Modal && !NervePopover && !CodeEditor";
/// Trees and the repository list use Alt+arrows themselves.
const MESSAGES: &str =
    "Workspace && !Modal && !NervePopover && !TextArea && !CodeEditor && !TreeView && !GitRepoList";
/// The composer's own editor.
const COMPOSER: &str = "Composer > (TextArea && !NervePopover)";

pub fn bind_keys(cx: &mut App) {
    let platform = Platform::current();
    let mac = platform.is_mac();
    cx.bind_keys([
        KeyBinding::new(secondary!("q"), Quit, None),
        KeyBinding::new(secondary!("n"), NewConversation, None),
        KeyBinding::new(
            secondary!("shift-n"),
            NewConversationFromProject,
            Some(PAGE),
        ),
        KeyBinding::new(secondary!("o"), OpenFolder, Some(PAGE)),
        KeyBinding::new(secondary!("k"), SearchConversations, Some(PAGE)),
        KeyBinding::new(secondary!("p"), GoToFile, Some(PAGE)),
        KeyBinding::new("alt-enter", RevealFile, Some("GoToFile")),
        KeyBinding::new(secondary!("shift-f"), SearchInFiles, Some(PAGE)),
        KeyBinding::new(secondary!("l"), FocusComposer, None),
        KeyBinding::new(secondary!("w"), CloseTab, Some("Workspace")),
        // Like the web's Pane commands (not while typing).
        KeyBinding::new(
            secondary!("shift-w"),
            CloseOtherTabs,
            Some("Workspace && !TextArea && !CodeEditor"),
        ),
        KeyBinding::new(
            secondary!("r"),
            RefreshTab,
            Some("Workspace && !TextArea && !CodeEditor"),
        ),
        // Physical keys on every layout: the fallback for Mod+[ and ].
        KeyBinding::new("ctrl-pageup", PreviousTab, Some(PAGE)),
        KeyBinding::new("ctrl-pagedown", NextTab, Some(PAGE)),
        KeyBinding::new("alt-up", PreviousMessage, Some(MESSAGES)),
        KeyBinding::new("alt-down", NextMessage, Some(MESSAGES)),
        KeyBinding::new(secondary!("shift-h"), ToggleHistory, Some(PAGE)),
        KeyBinding::new(secondary!("."), StopRun, Some(PAGE)),
        KeyBinding::new("shift-tab", FocusPrevious, Some("Workspace")),
        KeyBinding::new("shift-tab", CycleProfile, Some(COMPOSER)),
        // Option+letter types a character on macOS.
        KeyBinding::new(
            if mac { "ctrl-alt-m" } else { "alt-m" },
            CycleModel,
            Some(COMPOSER),
        ),
        KeyBinding::new(
            if mac { "ctrl-alt-t" } else { "alt-t" },
            CycleReasoning,
            Some(COMPOSER),
        ),
        KeyBinding::new(
            if mac { "ctrl-alt-p" } else { "alt-p" },
            CyclePermissions,
            Some(PAGE),
        ),
        KeyBinding::new(secondary!("b"), ToggleLeftDock, Some("Workspace")),
        KeyBinding::new(secondary!("alt-b"), ToggleRightDock, Some("Workspace")),
        KeyBinding::new(secondary!("j"), ToggleBottomDock, Some("Workspace")),
        KeyBinding::new(secondary!("="), ZoomIn, Some("Workspace")),
        KeyBinding::new(secondary!("+"), ZoomIn, Some("Workspace")),
        KeyBinding::new(secondary!("-"), ZoomOut, Some("Workspace")),
        KeyBinding::new(secondary!("0"), ZoomReset, Some("Workspace")),
        KeyBinding::new("tab", FocusNext, Some("Workspace")),
        KeyBinding::new("escape", Dismiss, Some("Workspace")),
    ]);
    if mac {
        // What every Mac app answers to; the menu bar shows them.
        cx.bind_keys([
            KeyBinding::new("cmd-,", OpenSettings, Some(PAGE)),
            KeyBinding::new("cmd-h", HideApp, None),
            KeyBinding::new("cmd-alt-h", HideOtherApps, None),
            KeyBinding::new("cmd-m", MinimizeWindow, None),
            KeyBinding::new("cmd-ctrl-f", ToggleFullScreen, None),
        ]);
    }
    if platform == Platform::Linux {
        // IBus takes Ctrl+. for its emoji picker. X11 and Wayland report
        // the shifted character: `>` on US keys, `:` on German ones.
        cx.bind_keys(
            ["ctrl->", "ctrl-:", "ctrl-shift-."]
                .map(|keys| KeyBinding::new(keys, StopRun, Some(PAGE))),
        );
    }
    // Keys that sit elsewhere on other layouts: macOS and Windows translate
    // them to the current layout's character at the same place.
    let mut laid_out = vec![
        laid_out_binding(secondary!("["), PreviousTab, NOT_EDITOR, cx),
        laid_out_binding(secondary!("]"), NextTab, NOT_EDITOR, cx),
    ];
    for (index, digit) in ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
        .into_iter()
        .enumerate()
    {
        let keys = format!("{}-{digit}", if mac { "cmd" } else { "ctrl" });
        laid_out.push(laid_out_binding(&keys, SelectTab(index), NOT_EDITOR, cx));
    }
    cx.bind_keys(laid_out);
}

fn laid_out_binding(keys: &str, action: impl Action, context: &str, cx: &App) -> KeyBinding {
    let predicate = KeyBindingContextPredicate::parse(context).expect("a context predicate");
    KeyBinding::load(
        keys,
        Box::new(action),
        Some(predicate.into()),
        true,
        None,
        cx,
    )
    .expect("a keystroke")
}

/// `Ctrl+Shift+W`, or `⇧⌘W` on a Mac.
pub fn key_label(key: &Keystroke, platform: Platform) -> String {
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
    let held = if platform.is_mac() {
        [
            (m.control, "⌃"),
            (m.alt, "⌥"),
            (m.shift, "⇧"),
            (m.platform, "⌘"),
        ]
    } else {
        let logo = if platform == Platform::Windows {
            "Win+"
        } else {
            "Super+"
        };
        [
            (m.control, "Ctrl+"),
            (m.alt, "Alt+"),
            (m.shift, "Shift+"),
            (m.platform, logo),
        ]
    };
    held.into_iter()
        .filter_map(|(on, label)| on.then_some(label))
        .chain([name.as_str()])
        .collect()
}

/// The keys bound to each action name, each combination once.
pub fn bound_keys(action: &str, cx: &App) -> Vec<String> {
    let platform = Platform::current();
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut keys: Vec<String> = Vec::new();
    for binding in keymap.bindings().filter(|b| b.action().name() == action) {
        // What X11 reports for Ctrl+Shift+. , which is listed itself.
        if action == "nerve::StopRun"
            && binding
                .keystrokes()
                .iter()
                .any(|k| matches!(k.inner().key.as_str(), ">" | ":"))
        {
            continue;
        }
        let label = binding
            .keystrokes()
            .iter()
            .map(|k| key_label(k.inner(), platform))
            .collect::<Vec<_>>()
            .join(" ");
        if !keys.contains(&label) {
            keys.push(label);
        }
    }
    // One entry for the nine tab keys.
    if action == "nerve::SelectTab" && keys.len() > 2 {
        keys = vec![format!("{} … {}", keys[0], keys[keys.len() - 1])];
    }
    keys
}

/// The key shown in the tooltip of the button that does the same.
pub fn hint(action: &dyn Action, cx: &App) -> Option<SharedString> {
    bound_keys(action.name(), cx)
        .into_iter()
        .next()
        .map(SharedString::from)
}

#[cfg(test)]
#[path = "tests/actions.rs"]
mod tests;
