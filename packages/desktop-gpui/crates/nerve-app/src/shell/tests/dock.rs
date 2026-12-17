use super::*;

fn layout() -> Layout {
    let mut l = Layout::default();
    l.reconcile(&[
        ("conversations", DockSide::Left),
        ("files", DockSide::Left),
        ("details", DockSide::Right),
        ("logs", DockSide::Bottom),
    ]);
    l
}

#[test]
fn reconcile_places_new_panels_and_drops_unknown_ones() {
    let mut l = layout();
    assert_eq!(l.left.panels, ["conversations", "files"]);
    assert_eq!(l.left.active.as_deref(), Some("conversations"));
    l.right.panels.push("gone".into());
    l.reconcile(&[
        ("conversations", DockSide::Left),
        ("details", DockSide::Right),
    ]);
    assert_eq!(l.left.panels, ["conversations"]);
    assert_eq!(l.right.panels, ["details"]);
}

#[test]
fn moving_a_panel_activates_it_and_fixes_the_source_dock() {
    let mut l = layout();
    l.move_panel("conversations", DockSide::Right, Some(0));
    assert_eq!(l.right.panels, ["conversations", "details"]);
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
    l.hide_panel("logs");
    assert!(!l.bottom.visible());
    l.reconcile(&[("logs", DockSide::Bottom)]);
    assert!(l.bottom.panels.is_empty());
    l.move_panel("logs", DockSide::Left, None);
    assert!(l.hidden.is_empty());
    assert_eq!(l.left.panels.last().map(String::as_str), Some("logs"));
}
