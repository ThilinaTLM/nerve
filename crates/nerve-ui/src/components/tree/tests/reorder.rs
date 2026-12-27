use super::*;
use crate::components::tree::NodeSpec;

type Model = TreeModel<&'static str>;

/// ```text
/// a
/// f/
///   f1
///   f2/
/// b
/// g/   (empty)
/// ```
fn sample() -> Model {
    let mut m = Model::new();
    m.set_children(
        None,
        vec![
            NodeSpec::leaf("a", "a"),
            NodeSpec::branch("f", "f"),
            NodeSpec::leaf("b", "b"),
            NodeSpec::branch("g", "g"),
        ],
    );
    m.set_children(
        Some(&"f"),
        vec![NodeSpec::leaf("f1", "f1"), NodeSpec::branch("f2", "f2")],
    );
    m
}

fn drop(
    m: &Model,
    key: &'static str,
    movement: ReorderKey,
    moving: &[&'static str],
) -> Option<String> {
    let moving: HashSet<_> = moving.iter().copied().collect();
    m.key_drop(&key, movement, &moving)
        .map(|(k, z)| format!("{k}:{z:?}"))
}

#[test]
fn containers_use_quarters_and_leaves_halves() {
    assert_eq!(zone_from_ratio(0.1, true), ReorderZone::Before);
    assert_eq!(zone_from_ratio(0.5, true), ReorderZone::Inside);
    assert_eq!(zone_from_ratio(0.9, true), ReorderZone::After);
    assert_eq!(zone_from_ratio(0.4, false), ReorderZone::Before);
    assert_eq!(zone_from_ratio(0.6, false), ReorderZone::After);
}

#[test]
fn empty_branches_contain_and_leaves_do_not() {
    let m = sample();
    assert!(m.can_contain(&"g"));
    assert!(!m.can_contain(&"a"));
}

#[test]
fn after_an_expanded_container_means_before_its_first_child() {
    let mut m = sample();
    assert_eq!(
        m.normalize_drop(&"f", ReorderZone::After),
        ("f", ReorderZone::After)
    );
    m.expand(&"f");
    assert_eq!(
        m.normalize_drop(&"f", ReorderZone::After),
        ("f1", ReorderZone::Before)
    );
    assert_eq!(
        m.normalize_drop(&"f", ReorderZone::Inside),
        ("f", ReorderZone::Inside)
    );
    // Open but empty: stays.
    m.expand(&"g");
    m.set_children(Some(&"g"), vec![]);
    assert_eq!(
        m.normalize_drop(&"g", ReorderZone::After),
        ("g", ReorderZone::After)
    );
}

#[test]
fn keyboard_moves_resolve_targets_among_siblings() {
    let m = sample();
    let at = |k, mv| drop(&m, k, mv, &[]);
    assert_eq!(at("b", ReorderKey::Up).as_deref(), Some("f:Before"));
    assert_eq!(at("a", ReorderKey::Up), None);
    assert_eq!(at("b", ReorderKey::Down).as_deref(), Some("g:After"));
    assert_eq!(at("g", ReorderKey::Down), None);
    assert_eq!(at("b", ReorderKey::In).as_deref(), Some("f:Inside"));
    assert_eq!(at("f", ReorderKey::In), None);
    assert_eq!(at("f1", ReorderKey::Out).as_deref(), Some("f:After"));
    assert_eq!(at("a", ReorderKey::Out), None);
}

#[test]
fn keyboard_moves_skip_rows_that_move_along() {
    let m = sample();
    assert_eq!(
        drop(&m, "g", ReorderKey::Up, &["b"]).as_deref(),
        Some("f:Before")
    );
    assert_eq!(
        drop(&m, "a", ReorderKey::Down, &["f"]).as_deref(),
        Some("b:After")
    );
    assert_eq!(drop(&m, "f1", ReorderKey::Out, &["f"]), None);
}
