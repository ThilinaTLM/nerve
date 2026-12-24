use futures::channel::mpsc::unbounded;
use gpui::{AppContext as _, TestAppContext};
use nerve_client::DaemonTarget;

use super::*;

/// The model of a hub without a daemon, showing one loaded note.
fn model(cx: &mut TestAppContext) -> Entity<NotesModel> {
    let hub = cx.new(|cx| {
        Hub::with_channels(
            DaemonTarget::new(std::env::temp_dir().join("nerve-gpui-no-daemon")),
            None,
            (Client::offline(), unbounded().1),
            (Client::offline(), unbounded().1),
            cx,
        )
    });
    hub.update(cx, |hub, cx| hub.select_project("proj_1".into(), cx));
    let model = hub.read_with(cx, |hub, _| hub.notes.clone());
    model.update(cx, |m, cx| m.set_visible(true, cx));
    cx.run_until_parked();
    list(&model, "old", 1, cx);
    model
}

/// The daemon's answer to a read that was sent last.
fn list(model: &Entity<NotesModel>, content: &str, second: u32, cx: &mut TestAppContext) {
    let note = Note {
        id: "note_1".into(),
        content: content.into(),
        created_at: "2026-01-01T00:00:00.000Z".into(),
        updated_at: format!("2026-01-01T00:00:{second:02}.000Z"),
    };
    model.update(cx, |m, cx| {
        let generation = m.projects["proj_1"].generation;
        m.apply_list("proj_1", generation, Ok(vec![note]), cx)
    });
}

fn note(model: &Entity<NotesModel>, cx: &TestAppContext) -> Entry {
    model.read_with(cx, |m, _| {
        m.projects["proj_1"].notes.get("note_1").unwrap().clone()
    })
}

#[gpui::test]
fn text_is_saved_when_typing_pauses_and_kept_when_that_fails(cx: &mut TestAppContext) {
    let model = model(cx);
    model.update(cx, |m, cx| m.edit("proj_1", "note_1", "new", cx));
    cx.executor().advance_clock(SAVE_DELAY / 2);
    cx.run_until_parked();
    assert_eq!(note(&model, cx).error(), None, "not tried yet");
    cx.executor().advance_clock(SAVE_DELAY);
    cx.run_until_parked();
    let entry = note(&model, cx);
    assert!(entry.error().is_some());
    assert_eq!(entry.text(), "new");
    assert_eq!(model.read_with(cx, |m, _| m.unsaved_count()), 1);
}

#[gpui::test]
fn flushing_tries_at_once_and_reports_what_stays_unsaved(cx: &mut TestAppContext) {
    let model = model(cx);
    model.update(cx, |m, cx| m.edit("proj_1", "note_1", "new", cx));
    let flushed = model.update(cx, |m, cx| m.flush(cx));
    cx.foreground_executor().spawn(flushed).detach();
    cx.run_until_parked();
    assert!(note(&model, cx).error().is_some());
    assert!(!note(&model, cx).is_saving());

    // A conflict is not saved over: quitting has to ask.
    list(&model, "theirs", 2, cx);
    let flushed = model.update(cx, |m, cx| m.flush(cx));
    assert!(flushed.is_ready());
    assert_eq!(note(&model, cx).conflict(), Some(Conflict::Changed));
    assert_eq!(model.read_with(cx, |m, _| m.unsaved_count()), 1);
    model.update(cx, |m, cx| m.discard_unsaved(cx));
    assert_eq!(model.read_with(cx, |m, _| m.unsaved_count()), 0);
}

#[gpui::test]
fn an_answer_to_an_older_read_is_ignored(cx: &mut TestAppContext) {
    let model = model(cx);
    model.update(cx, |m, cx| {
        let old = m.projects["proj_1"].generation;
        m.reload("proj_1", false, cx);
        m.apply_list("proj_1", old, Ok(vec![]), cx);
    });
    assert_eq!(note(&model, cx).text(), "old");
}
