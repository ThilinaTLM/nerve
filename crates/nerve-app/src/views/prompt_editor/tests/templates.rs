//! Typing `/` in the composer's editor, with keys.

use futures::channel::mpsc::unbounded;
use gpui::{AppContext as _, ClipboardItem, TestAppContext, VisualTestContext};
use nerve_client::{Client, DaemonTarget};
use nerve_ui::{Theme, ThemeId};

use super::*;
use crate::hub::Hub;
use crate::views::prompt_editor::PromptContext;

fn template(name: &str, text: &str) -> PromptTemplate {
    PromptTemplate {
        name: name.into(),
        text: text.into(),
        source: PromptTemplateSource::User,
        state: PromptTemplateState::Active,
        overridden: false,
    }
}

/// An editor whose templates have not been read, without a server.
fn offline_editor(cx: &mut TestAppContext) -> (Entity<PromptEditor>, &mut VisualTestContext) {
    let (_, conversations) = unbounded();
    let (_, workbench) = unbounded();
    cx.update(|cx| {
        cx.set_global(Theme::new(ThemeId::NerveDark));
        nerve_ui::text_area::bind_keys(cx);
    });
    let (editor, cx) = cx.add_window_view(|_, cx| {
        let hub = cx.new(|cx| {
            Hub::with_channels(
                DaemonTarget::new(std::env::temp_dir().join("nerve-gpui-no-daemon")),
                None,
                (Client::offline(), conversations),
                (Client::offline(), workbench),
                cx,
            )
        });
        PromptEditor::new(hub, "", Rc::new(|_| PromptContext::default()), cx).with_templates(cx)
    });
    cx.update(|window, cx| window.focus(&editor.focus_handle(cx), cx));
    (editor, cx)
}

fn editor(cx: &mut TestAppContext) -> (Entity<PromptEditor>, &mut VisualTestContext) {
    let (editor, cx) = offline_editor(cx);
    set_templates(&editor, cx);
    cx.run_until_parked();
    (editor, cx)
}

fn set_templates(editor: &Entity<PromptEditor>, cx: &mut VisualTestContext) {
    editor.update(cx, |editor, cx| {
        let templates = editor.hub.read(cx).templates.clone();
        templates.update(cx, |t, cx| {
            t.set(
                vec![
                    template("merge-with-pr", "Merge it."),
                    template("pr", "Open it."),
                    template("bug", "Saw: {{cursor}}\n{{clipboard}}"),
                ],
                cx,
            )
        });
    });
}

fn text(editor: &Entity<PromptEditor>, cx: &mut VisualTestContext) -> String {
    editor.read_with(cx, |editor, cx| editor.text(cx).to_string())
}

#[gpui::test]
fn enter_inserts_the_typed_command_as_one_undoable_edit(cx: &mut TestAppContext) {
    let (editor, cx) = editor(cx);
    let mut events = cx.events::<PromptEditorEvent, _>(&editor);
    cx.simulate_input("Fix it. /pr");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(&editor, cx), "Fix it. Open it.");
    let sent = std::iter::from_fn(|| events.try_recv().ok())
        .any(|event| event == PromptEditorEvent::Submit);
    assert!(!sent, "inserting never sends");
    editor.read_with(cx, |editor, _| assert!(editor.template_list.is_none()));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(&editor, cx), "Fix it. /pr");
}

#[gpui::test]
fn a_path_opens_nothing_and_escape_closes_the_list(cx: &mut TestAppContext) {
    let (editor, cx) = editor(cx);
    let open = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| editor.template_list.is_some())
    };
    cx.simulate_input("/usr/bin");
    assert!(!open(cx));
    cx.simulate_input(" /p");
    assert!(open(cx));
    cx.simulate_keystrokes("escape");
    assert!(!open(cx));
    cx.simulate_input("r");
    assert!(!open(cx), "it stays closed for this command");
    cx.simulate_input(" /p");
    assert!(open(cx));
}

#[gpui::test]
fn placeholders_take_the_caret_and_the_copied_text(cx: &mut TestAppContext) {
    let (editor, cx) = editor(cx);
    let mut events = cx.events::<PromptEditorEvent, _>(&editor);
    cx.write_to_clipboard(ClipboardItem::new_string("error {{cursor}} /pr\n".into()));
    cx.simulate_input("/bug");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    cx.simulate_input("x");
    assert_eq!(text(&editor, cx), "Saw: x\nerror {{cursor}} /pr");

    editor.update(cx, |editor, cx| editor.clear(cx));
    cx.write_to_clipboard(ClipboardItem::new_string("\n".into()));
    while events.try_recv().is_ok() {}
    cx.simulate_input("/bug");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(text(&editor, cx), "Saw: \n");
    let told = std::iter::from_fn(|| events.try_recv().ok()).any(|event| {
        matches!(event, PromptEditorEvent::Template(notice)
            if notice.text == "The clipboard has no text to insert.")
    });
    assert!(told);
}

#[gpui::test]
fn a_failed_read_is_not_repeated_and_the_list_opens_once_there_are_templates(
    cx: &mut TestAppContext,
) {
    let (editor, cx) = offline_editor(cx);
    let failed = Rc::new(Cell::new(0));
    let _failures = editor.update(cx, |editor, cx| {
        let (templates, failed) = (editor.hub.read(cx).templates.clone(), failed.clone());
        cx.observe(&templates, move |_, _, _| failed.set(failed.get() + 1))
    });
    editor.update(cx, |editor, cx| editor.set_text("/", cx));
    // Bounded: reading again on every failure would never park.
    for _ in 0..200 {
        cx.executor().tick();
    }
    assert_eq!(failed.get(), 1);
    set_templates(&editor, cx);
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| assert!(editor.template_list.is_some()));
}
