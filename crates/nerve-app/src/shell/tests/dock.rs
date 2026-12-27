use super::*;

fn layout() -> Layout {
    let mut l = Layout::default();
    l.reconcile(&[
        ("conversations", DockSide::Left),
        ("files", DockSide::Left),
        ("git", DockSide::Right),
    ]);
    l
}

#[test]
fn reconcile_places_new_panels_and_drops_unknown_ones() {
    let mut l = layout();
    assert_eq!(l.left.panels, ["conversations", "files"]);
    assert_eq!(l.left.active.as_deref(), Some("conversations"));
    l.right.panels.push("gone".into());
    l.reconcile(&[("conversations", DockSide::Left), ("git", DockSide::Right)]);
    assert_eq!(l.left.panels, ["conversations"]);
    assert_eq!(l.right.panels, ["git"]);
}

#[test]
fn moving_a_panel_activates_it_and_fixes_the_source_dock() {
    let mut l = layout();
    l.move_panel("conversations", DockSide::Right, Some(0));
    assert_eq!(l.right.panels, ["conversations", "git"]);
    assert_eq!(l.right.active.as_deref(), Some("conversations"));
    assert_eq!(l.left.panels, ["files"]);
    assert_eq!(l.left.active.as_deref(), Some("files"));
}

#[test]
fn reordering_within_a_dock_accounts_for_the_removed_slot() {
    let mut l = layout();
    // Drop "conversations" before index 2 (after "files").
    l.move_panel("conversations", DockSide::Left, Some(2));
    assert_eq!(l.left.panels, ["files", "conversations"]);
}

#[test]
fn hidden_panels_are_not_re_added_and_return_on_move() {
    let mut l = layout();
    l.hide_panel("git");
    assert!(!l.right.visible());
    l.reconcile(&[("git", DockSide::Right)]);
    assert!(l.right.panels.is_empty());
    l.move_panel("git", DockSide::Left, None);
    assert!(l.hidden.is_empty());
    assert_eq!(l.left.panels.last().map(String::as_str), Some("git"));
}

#[test]
fn an_extension_panel_returns_to_its_place() {
    let builtin = [("conversations", DockSide::Left), ("git", DockSide::Right)];
    let mut with = builtin.to_vec();
    with.push(("ext:rephrase/main", DockSide::Right));
    let mut l = Layout::default();
    l.reconcile(&with);
    l.move_panel("ext:rephrase/main", DockSide::Left, Some(0));
    // Another project, and a restart before the list of panels arrives.
    l.reconcile(&builtin);
    assert_eq!(l.left.panels, ["conversations"]);
    assert_eq!(l.left.active.as_deref(), Some("conversations"));
    let mut l: Layout = serde_json::from_value(serde_json::to_value(l).unwrap()).unwrap();
    l.reconcile(&builtin);
    l.reconcile(&with);
    assert_eq!(l.left.panels, ["ext:rephrase/main", "conversations"]);
    assert_eq!(l.left.active.as_deref(), Some("ext:rephrase/main"));
    // A hidden one stays hidden.
    l.hide_panel("ext:rephrase/main");
    l.reconcile(&builtin);
    l.reconcile(&with);
    assert_eq!(l.side_of("ext:rephrase/main"), None);
}

#[test]
fn a_stored_layout_without_a_bottom_dock_gets_a_closed_one() {
    let mut value = serde_json::to_value(layout()).unwrap();
    value.as_object_mut().unwrap().remove("bottom");
    let mut l: Layout = serde_json::from_value(value).unwrap();
    assert!(l.bottom.panels.is_empty() && !l.bottom.open);
    l.move_panel("git", DockSide::Bottom, None);
    assert!(l.bottom.visible());
    assert_eq!(l.side_of("git"), Some(DockSide::Bottom));
}
