use super::*;

fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn pair(from: &str, to: &str) -> PathPair {
    PathPair {
        from: from.into(),
        to: to.into(),
    }
}

#[test]
fn moves_join_the_target_and_skip_entries_already_there() {
    let plan = plan_drop(&paths(&["a/x.rs", "b/y.rs", "t/z.rs"]), "t", DropMode::Move).unwrap();
    assert_eq!(plan, [pair("a/x.rs", "t/x.rs"), pair("b/y.rs", "t/y.rs")]);
    assert_eq!(
        plan_drop(&paths(&["t/z.rs"]), "t", DropMode::Move),
        Err("Already in that folder.".into())
    );
}

#[test]
fn copies_into_the_same_folder_are_kept_for_renaming() {
    let plan = plan_drop(&paths(&["t/z.rs"]), "t", DropMode::Copy).unwrap();
    assert_eq!(plan, [pair("t/z.rs", "t/z.rs")]);
}

#[test]
fn a_folder_cannot_go_into_itself_or_below() {
    for target in ["a", "a/b"] {
        assert_eq!(
            plan_drop(&paths(&["a"]), target, DropMode::Move),
            Err("Cannot drop a folder into itself.".into())
        );
    }
    // A sibling with the same prefix is fine.
    assert!(plan_drop(&paths(&["a"]), "ab", DropMode::Move).is_ok());
}

#[test]
fn the_root_and_name_clashes_are_refused() {
    assert!(plan_drop(&paths(&[""]), "t", DropMode::Move).is_err());
    assert_eq!(
        plan_drop(&paths(&["a/x", "b/x"]), "t", DropMode::Move),
        Err("Two items would have the same name.".into())
    );
}

#[test]
fn moving_to_the_root_works() {
    assert_eq!(
        plan_drop(&paths(&["a/x"]), "", DropMode::Move).unwrap(),
        [pair("a/x", "x")]
    );
}

#[test]
fn copy_names_avoid_taken_names_and_each_other() {
    let mut taken: HashSet<String> = ["a.rs", "a copy.rs"].map(String::from).into();
    let plan = plan_copy_names(
        &[
            ("a.rs".into(), false),
            ("x/a.rs".into(), false),
            ("d".into(), true),
        ],
        "t",
        &mut taken,
    );
    assert_eq!(
        plan,
        [
            pair("a.rs", "t/a copy 2.rs"),
            pair("x/a.rs", "t/a copy 3.rs"),
            pair("d", "t/d"),
        ]
    );
}

#[test]
fn names_are_validated_against_siblings() {
    let siblings: HashSet<String> = ["a.rs", "b.rs"].map(String::from).into();
    assert_eq!(
        validate_name(" ", &siblings, None),
        Some("Enter a name.".into())
    );
    assert!(validate_name("..", &siblings, None).is_some());
    assert!(validate_name("x/y", &siblings, None).is_some());
    assert!(validate_name("x\\y", &siblings, None).is_some());
    assert_eq!(
        validate_name("a.rs", &siblings, None),
        Some("“a.rs” already exists here.".into())
    );
    // Renaming to its own name is a no-op, not a clash.
    assert_eq!(validate_name("a.rs", &siblings, Some("a.rs")), None);
    assert_eq!(validate_name(" c.rs ", &siblings, Some("a.rs")), None);
}

#[test]
fn the_delete_prompt_names_what_goes() {
    let (title, text, label) = delete_prompt(&["a.rs"], false);
    assert_eq!(title, "Move to trash?");
    assert!(text.starts_with("“a.rs” will be moved"));
    assert_eq!(label, "Move to Trash");
    let (title, text, _) = delete_prompt(&["a", "b", "c"], true);
    assert_eq!(title, "Delete permanently?");
    assert!(text.starts_with("3 items will be permanently"));
    assert!(!needs_delete_confirmation(1));
    assert!(needs_delete_confirmation(2));
}
