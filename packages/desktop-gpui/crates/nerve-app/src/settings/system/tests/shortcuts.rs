use gpui::TestAppContext;

use super::*;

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
    assert_eq!(key_label(&key("ctrl-shift-w"), false), "Ctrl+Shift+W");
    assert_eq!(key_label(&key("cmd-shift-w"), true), "⇧⌘W");
    assert_eq!(key_label(&key("shift-escape"), false), "Shift+Esc");
}
