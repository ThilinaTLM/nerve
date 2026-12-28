use gpui::{KeyContext, Keystroke, TestAppContext};

use super::*;

/// Where the focus can be, outermost context first.
const PLACES: &[&[&str]] = &[
    &["Workspace"],
    &["Workspace", "TextArea"],
    &["Workspace", "Composer", "TextArea"],
    &["Workspace", "Composer", "NervePopover", "TextArea"],
    &["Workspace", "CodeEditor", "Input"],
    &["Workspace", "Settings", "TextArea"],
    &["Workspace", "TreeView"],
    &["Workspace", "TreeView reorder"],
    &["Workspace", "TreeView editing", "TextArea"],
    &["Workspace", "FilesPanel", "TreeView"],
    &["Workspace", "LaunchesPanel", "TreeView reorder"],
    &["Workspace", "GitPanel", "TreeView"],
    &["Workspace", "GitPanel", "TextArea"],
    &["Workspace", "GitPanel", "GitRepoList"],
    &["Workspace", "PdfView"],
    &["Workspace", "Modal"],
    &["Workspace", "Modal", "TextArea"],
    &["Workspace", "Modal", "GoToFile", "TextArea"],
    &["Workspace", "NervePopover"],
];

/// A tree with reordering replaces the recursive expand and collapse keys.
const OVERRIDES: &[(&str, &str)] = &[
    ("tree_view::ExpandRecursive", "tree_view::ReorderIn"),
    ("tree_view::CollapseRecursive", "tree_view::ReorderOut"),
];

/// Every binding `main` makes, as on `platform`.
fn bind_everything(platform: Platform, cx: &mut App) {
    platform.simulate(|| {
        cx.set_global(nerve_ui::Theme::new(nerve_ui::ThemeId::NerveDark));
        nerve_ui::text_area::bind_keys(cx);
        nerve_ui::prelude::bind_modal_keys(cx);
        nerve_ui::components::tree::bind_keys(cx);
        nerve_ui::code_editor::bind_keys(cx);
        crate::pdf::bind_keys(cx);
        crate::panels::files::bind_keys(cx);
        crate::panels::git::bind_keys(cx);
        crate::panels::launches::bind_keys(cx);
        bind_keys(cx);
        crate::views::prompt_editor::bind_keys(cx);
    });
}

fn contexts(place: &[&str]) -> Vec<KeyContext> {
    place
        .iter()
        .map(|c| KeyContext::parse(c).expect("a context"))
        .collect()
}

/// The actions `keys` runs with the focus at `place`, the one that wins first.
fn runs(keys: &str, place: &[&str], cx: &App) -> Vec<&'static str> {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let typed = [Keystroke::parse(Box::leak(keys.to_string().into_boxed_str())).expect("keys")];
    keymap
        .bindings_for_input(&typed, &contexts(place))
        .0
        .iter()
        .map(|b| b.action().name())
        .collect()
}

/// Pairs of different actions bound to one key in the same context.
fn conflicts(cx: &App) -> Vec<String> {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    // The editor engine's own bindings are there to be overridden.
    let ours: Vec<&KeyBinding> = keymap
        .bindings()
        .filter(|b| {
            !["input::", "gpui_base::", "editor::"]
                .iter()
                .any(|engine| b.action().name().starts_with(engine))
        })
        .collect();
    let mut found = Vec::new();
    for place in PLACES {
        let stack = contexts(place);
        let depth = |b: &KeyBinding| b.predicate().map_or(Some(0), |p| p.depth_of(&stack));
        for (i, a) in ours.iter().enumerate() {
            for b in &ours[i + 1..] {
                let same_keys = a.keystrokes().len() == b.keystrokes().len()
                    && a.keystrokes()
                        .iter()
                        .zip(b.keystrokes())
                        .all(|(x, y)| x.inner() == y.inner());
                if !same_keys
                    || a.action().partial_eq(b.action())
                    || depth(a).is_none()
                    || depth(a) != depth(b)
                    || OVERRIDES.contains(&(a.action().name(), b.action().name()))
                {
                    continue;
                }
                let line = format!(
                    "{:?} {:?} in {place:?}: {} and {}",
                    a.keystrokes()[0].inner().modifiers,
                    a.keystrokes()[0].inner().key,
                    a.action().name(),
                    b.action().name()
                );
                if !found.contains(&line) {
                    found.push(line);
                }
            }
        }
    }
    found
}

fn no_conflicts(platform: Platform, cx: &mut TestAppContext) {
    cx.update(|cx| {
        bind_everything(platform, cx);
        assert_eq!(conflicts(cx), Vec::<String>::new());
    });
}

#[gpui::test]
fn no_two_bindings_conflict_on_linux(cx: &mut TestAppContext) {
    no_conflicts(Platform::Linux, cx);
}

#[gpui::test]
fn no_two_bindings_conflict_on_macos(cx: &mut TestAppContext) {
    no_conflicts(Platform::Mac, cx);
}

#[gpui::test]
fn no_two_bindings_conflict_on_windows(cx: &mut TestAppContext) {
    no_conflicts(Platform::Windows, cx);
}

#[gpui::test]
fn macos_leaves_option_letters_and_system_keys_alone(cx: &mut TestAppContext) {
    cx.update(|cx| {
        bind_everything(Platform::Mac, cx);
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        for binding in keymap.bindings() {
            let key = binding.keystrokes()[0].inner();
            let m = key.modifiers;
            // Option+letter types a character wherever there is a field.
            if m.alt && !m.control && !m.platform && key.key.chars().count() == 1 {
                let typing = ["Workspace", "Composer", "TextArea"];
                assert!(
                    binding
                        .predicate()
                        .and_then(|p| p.depth_of(&contexts(&typing)))
                        .is_none(),
                    "{key:?} {}",
                    binding.action().name()
                );
            }
            // ⇧⌘H is free: only ⌘H hides the app.
            let system = m.platform
                && !m.alt
                && !m.control
                && (["m", "`"].contains(&&*key.key) || key.key == "h" && !m.shift);
            let menu_bar = ["nerve::HideApp", "nerve::MinimizeWindow"];
            assert!(
                !system || menu_bar.contains(&binding.action().name()),
                "{key:?} belongs to macOS"
            );
        }
    });
}

#[gpui::test]
fn linux_keys_go_where_the_focus_is(cx: &mut TestAppContext) {
    cx.update(|cx| {
        bind_everything(Platform::Linux, cx);
        let composer: &[&str] = &["Workspace", "Composer", "TextArea"];
        let page: &[&str] = &["Workspace"];
        let editor: &[&str] = &["Workspace", "CodeEditor", "Input"];
        let first = |keys, place| runs(keys, place, cx).first().copied();
        assert_eq!(first("shift-tab", composer), Some("nerve::CycleProfile"));
        assert_eq!(first("shift-tab", page), Some("nerve::FocusPrevious"));
        assert_eq!(first("alt-m", composer), Some("nerve::CycleModel"));
        assert_eq!(first("alt-m", page), None);
        // What X11 reports for Ctrl+Shift+. on US and German keys.
        assert_eq!(first("ctrl->", composer), Some("nerve::StopRun"));
        assert_eq!(first("ctrl-:", page), Some("nerve::StopRun"));
        // The editor keeps indent and the digits.
        assert_eq!(first("ctrl-pagedown", editor), Some("nerve::NextTab"));
        assert_ne!(first("ctrl-]", editor), Some("nerve::NextTab"));
        assert_ne!(first("ctrl-1", editor), Some("nerve::SelectTab"));
        // Trees keep Alt+arrows, fields their text keys.
        let tree: &[&str] = &["Workspace", "FilesPanel", "TreeView"];
        assert_eq!(first("alt-up", page), Some("nerve::PreviousMessage"));
        assert_eq!(first("alt-up", tree), None);
        // The composer usually has the focus, so these work from it.
        for (keys, action) in [
            ("ctrl-k", "nerve::SearchConversations"),
            ("ctrl-o", "nerve::OpenFolder"),
            ("ctrl-shift-n", "nerve::NewConversationFromProject"),
        ] {
            assert_eq!(first(keys, composer), Some(action));
        }
        for (keys, action) in [
            ("ctrl-p", "nerve::GoToFile"),
            ("ctrl-shift-f", "nerve::SearchInFiles"),
        ] {
            for place in [composer, page, editor, tree] {
                assert_eq!(first(keys, place), Some(action), "{keys} in {place:?}");
            }
        }
        let go_to_file: &[&str] = &["Workspace", "Modal", "GoToFile", "TextArea"];
        assert_eq!(first("alt-enter", go_to_file), Some("nerve::RevealFile"));
        // Dialogs keep the keys to themselves.
        let dialog: &[&str] = &["Workspace", "Modal"];
        assert_eq!(first("ctrl-pagedown", dialog), None);
        assert_eq!(first("ctrl-k", dialog), None);
        assert_eq!(first("ctrl-.", dialog), None);
    });
}

#[gpui::test]
fn macos_menu_bar_shortcuts_run_one_action_each(cx: &mut TestAppContext) {
    cx.update(|cx| {
        bind_everything(Platform::Mac, cx);
        let composer: &[&str] = &["Workspace", "Composer", "TextArea"];
        for (keys, action) in [
            ("cmd-q", "nerve::Quit"),
            ("cmd-,", "nerve::OpenSettings"),
            ("cmd-h", "nerve::HideApp"),
            ("cmd-alt-h", "nerve::HideOtherApps"),
            ("cmd-m", "nerve::MinimizeWindow"),
            ("cmd-ctrl-f", "nerve::ToggleFullScreen"),
            ("cmd-c", "text_area::Copy"),
        ] {
            assert_eq!(runs(keys, composer, cx), [action], "{keys}");
        }
    });
}
