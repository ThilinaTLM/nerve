use gpui::TestAppContext;

use gpui::Keystroke;
use nerve_ui::platform::Platform;

use super::*;
use crate::actions::key_label;

#[gpui::test]
fn every_listed_action_has_a_key(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_global(nerve_ui::Theme::new(nerve_ui::ThemeId::NerveDark));
        // What `main` binds.
        nerve_ui::text_area::bind_keys(cx);
        nerve_ui::prelude::bind_modal_keys(cx);
        nerve_ui::components::tree::bind_keys(cx);
        nerve_ui::code_editor::bind_keys(cx);
        crate::pdf::bind_keys(cx);
        crate::panels::files::bind_keys(cx);
        crate::panels::git::bind_keys(cx);
        crate::panels::launches::bind_keys(cx);
        crate::actions::bind_keys(cx);
        crate::views::prompt_editor::bind_keys(cx);
        let unbound: Vec<&str> = GROUPS
            .iter()
            .flat_map(|g| g.1.iter())
            .filter(|(action, _)| bound_keys(action, cx).is_empty())
            .map(|(action, _)| *action)
            .collect();
        assert_eq!(unbound, Vec::<&str>::new());
    });
}

#[test]
fn keys_read_as_the_platform_writes_them() {
    fn key(text: &'static str) -> Keystroke {
        Keystroke::parse(text).expect("a keystroke")
    }
    let label = |text, platform| key_label(&key(text), platform);
    assert_eq!(label("ctrl-shift-w", Platform::Linux), "Ctrl+Shift+W");
    assert_eq!(label("cmd-shift-w", Platform::Mac), "⇧⌘W");
    assert_eq!(label("ctrl-alt-m", Platform::Mac), "⌃⌥M");
    assert_eq!(label("ctrl-pageup", Platform::Windows), "Ctrl+Page Up");
    assert_eq!(label("cmd-e", Platform::Windows), "Win+E");
}
