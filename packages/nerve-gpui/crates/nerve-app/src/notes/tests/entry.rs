use super::*;

fn note(id: &str, content: &str, updated: u32) -> Note {
    Note {
        id: id.into(),
        content: content.into(),
        created_at: "2026-01-01T00:00:00.000Z".into(),
        updated_at: format!("2026-01-01T00:00:{updated:02}.000Z"),
    }
}

fn one(content: &str) -> Notes {
    let mut notes = Notes::default();
    notes.read(vec![note("a", content, 1)]);
    notes
}

fn a(notes: &mut Notes) -> &mut Entry {
    notes.get_mut("a").unwrap()
}

#[test]
fn typing_saves_and_what_is_typed_meanwhile_is_saved_next() {
    let mut notes = one("old");
    let entry = a(&mut notes);
    assert!(entry.edit("new"));
    assert_eq!(entry.begin_save().as_deref(), Some("new"));
    assert!(entry.edit("newer"));
    assert_eq!(entry.begin_save(), None, "one save at a time");
    assert!(entry.saved(note("a", "new", 2)));
    assert_eq!(entry.text(), "newer");
    assert_eq!(entry.begin_save().as_deref(), Some("newer"));
    assert!(!entry.saved(note("a", "newer", 3)));
    assert!(!entry.is_unsaved());
}

#[test]
fn going_back_to_the_stored_text_during_a_save_is_saved_too() {
    let mut notes = one("old");
    let entry = a(&mut notes);
    entry.edit("new");
    entry.begin_save();
    assert!(entry.edit("old"));
    assert!(entry.saved(note("a", "new", 2)));
    assert_eq!(entry.begin_save().as_deref(), Some("old"));
}

#[test]
fn a_change_elsewhere_replaces_a_note_without_a_draft() {
    let mut notes = one("old");
    notes.read(vec![note("a", "theirs", 2)]);
    assert_eq!(a(&mut notes).text(), "theirs");
    assert_eq!(a(&mut notes).conflict(), None);
}

#[test]
fn a_change_elsewhere_pauses_saving_until_the_user_chooses() {
    let mut notes = one("old");
    a(&mut notes).edit("mine");
    notes.read(vec![note("a", "theirs", 2)]);
    let entry = a(&mut notes);
    assert_eq!(entry.conflict(), Some(Conflict::Changed));
    assert_eq!(entry.text(), "mine");
    assert!(!entry.edit("mine too"), "typing does not save");
    assert_eq!(entry.begin_save(), None);

    let mut theirs = notes.clone();
    a(&mut theirs).use_theirs();
    assert_eq!(a(&mut theirs).text(), "theirs");
    assert!(!a(&mut theirs).is_unsaved());

    a(&mut notes).keep_mine();
    assert_eq!(a(&mut notes).begin_save().as_deref(), Some("mine too"));
}

#[test]
fn our_own_save_read_back_is_no_conflict() {
    // The event of our save arrives before its answer, while typing goes on.
    let mut notes = one("old");
    a(&mut notes).edit("new");
    a(&mut notes).begin_save();
    a(&mut notes).edit("newer");
    notes.read(vec![note("a", "new", 2)]);
    assert_eq!(a(&mut notes).conflict(), None);
    assert_eq!(a(&mut notes).text(), "newer");

    // The connection broke after the daemon stored it.
    a(&mut notes).save_failed("lost".into());
    notes.read(vec![note("a", "new", 2)]);
    assert_eq!(a(&mut notes).conflict(), None);
    assert_eq!(a(&mut notes).begin_save().as_deref(), Some("newer"));

    // A list read before the save was stored.
    a(&mut notes).saved(note("a", "newer", 3));
    a(&mut notes).edit("newest");
    notes.read(vec![note("a", "new", 2)]);
    assert_eq!(a(&mut notes).conflict(), None);
    assert_eq!(a(&mut notes).text(), "newest");
}

#[test]
fn a_failed_save_that_did_arrive_clears_when_read_back() {
    let mut notes = one("old");
    a(&mut notes).edit("new");
    a(&mut notes).begin_save();
    a(&mut notes).save_failed("lost".into());
    assert_eq!(a(&mut notes).error(), Some("lost"));
    notes.read(vec![note("a", "new", 2)]);
    assert!(!a(&mut notes).is_unsaved());
    assert_eq!(a(&mut notes).error(), None);
}

#[test]
fn a_note_deleted_elsewhere_goes_unless_it_has_a_draft() {
    let mut notes = one("old");
    notes.read(vec![]);
    assert!(notes.entries().is_empty());

    let mut notes = one("old");
    a(&mut notes).edit("mine");
    notes.read(vec![]);
    // It stays through further lists, also with the old text typed again.
    a(&mut notes).edit("old");
    notes.read(vec![]);
    assert_eq!(a(&mut notes).conflict(), Some(Conflict::Deleted));
    assert_eq!(a(&mut notes).begin_save(), None);
}

#[test]
fn the_newest_note_comes_first_whatever_changed_last() {
    let mut older = note("b", "", 9);
    older.created_at = "2025-01-01T00:00:00.000Z".into();
    let mut notes = Notes::default();
    notes.read(vec![older, note("a", "", 1)]);
    let mut newest = note("c", "", 1);
    newest.created_at = "2026-02-01T00:00:00.000Z".into();
    notes.insert(newest.clone());
    notes.insert(newest);
    let ids: Vec<_> = notes.entries().iter().map(Entry::id).collect();
    assert_eq!(ids, ["c", "a", "b"]);
}
