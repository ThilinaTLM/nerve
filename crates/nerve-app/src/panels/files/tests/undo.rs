use super::*;

fn file(path: &str) -> Entry {
    Entry {
        path: path.into(),
        name: base_name(path).into(),
        kind: EntryKind::File,
        symlink: false,
        ignored: None,
    }
}

fn done(mode: DropMode, from: &str, to: &str) -> Done {
    Done::new(mode, from.into(), &file(to))
}

fn step(done: Vec<Done>) -> Step {
    Step { verb: "move", done }
}

fn listings(directories: &[(&str, &[&str])]) -> HashMap<String, Vec<Entry>> {
    directories
        .iter()
        .map(|(d, paths)| (d.to_string(), paths.iter().map(|p| file(p)).collect()))
        .collect()
}

#[test]
fn a_move_is_undone_only_into_a_free_place() {
    let s = step(vec![
        done(DropMode::Move, "a", "dir/a"),
        done(DropMode::Move, "b", "dir/b"),
    ]);
    assert_eq!(s.directories(), ["dir", ""]);
    let free = listings(&[("dir", &["dir/a", "dir/b"]), ("", &["other"])]);
    assert_eq!(check(&s, &free), Ok(()));
    let taken = listings(&[("dir", &["dir/a", "dir/b"]), ("", &["b"])]);
    assert!(check(&s, &taken).unwrap_err().contains("new “b”"));
}

#[test]
fn a_step_whose_result_is_gone_or_replaced_is_refused() {
    let s = step(vec![done(DropMode::Move, "old/a", "dir/a")]);
    let gone = listings(&[("dir", &[]), ("old", &[])]);
    assert!(check(&s, &gone).unwrap_err().contains("no longer there"));
    let mut replaced = listings(&[("dir", &["dir/a"]), ("old", &[])]);
    replaced.get_mut("dir").unwrap()[0].kind = EntryKind::Directory;
    assert!(check(&s, &replaced).unwrap_err().contains("replaced"));
    let no_parent = listings(&[("dir", &["dir/a"])]);
    assert!(check(&s, &no_parent).unwrap_err().contains("“old”"));
}

#[test]
fn a_copy_does_not_need_its_original() {
    let s = step(vec![done(DropMode::Copy, "a", "dir/a copy")]);
    assert_eq!(s.directories(), ["dir"]);
    assert_eq!(check(&s, &listings(&[("dir", &["dir/a copy"])])), Ok(()));
}

#[test]
fn only_edits_inside_a_copy_ask_first() {
    let s = step(vec![
        done(DropMode::Move, "m", "dir/m"),
        done(DropMode::Copy, "c", "c copy"),
    ]);
    let edited = |p: &str| s.edited_copy(&[p.to_string()]).is_some();
    assert!(edited("c copy") && edited("c copy/deep/file"));
    assert!(!edited("dir/m") && !edited("c copy 2") && !edited("c"));
}

#[test]
fn projects_keep_their_own_last_steps() {
    let mut stack = UndoStack::default();
    for i in 0..MAX_STEPS + 1 {
        stack.push("p", step(vec![done(DropMode::Move, "a", &format!("{i}"))]));
    }
    stack.push("p", step(Vec::new()));
    assert!(stack.last("q").is_none());
    let popped: Vec<Step> = std::iter::from_fn(|| stack.pop("p")).collect();
    assert_eq!(popped.len(), MAX_STEPS);
    assert_eq!(popped[0].done[0].to, MAX_STEPS.to_string());
}
