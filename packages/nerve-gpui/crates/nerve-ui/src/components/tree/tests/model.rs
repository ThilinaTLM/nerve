use super::*;

type Model = TreeModel<&'static str>;

fn leaf(k: &'static str) -> NodeSpec<&'static str> {
    NodeSpec::leaf(k, k)
}

fn dir(k: &'static str) -> NodeSpec<&'static str> {
    NodeSpec::branch(k, k)
}

/// ```text
/// a/
///   a1
///   a2
///   sub/
///     deep
/// b/   (unloaded)
/// c
/// ```
fn sample() -> Model {
    let mut m = Model::new();
    m.set_children(
        None,
        vec![dir("a"), NodeSpec::unloaded_branch("b", "b"), leaf("c")],
    );
    m.set_children(Some(&"a"), vec![leaf("a1"), leaf("a2"), dir("sub")]);
    m.set_children(Some(&"sub"), vec![leaf("deep")]);
    m
}

fn keys(m: &Model) -> Vec<&'static str> {
    m.rows().iter().filter_map(|r| r.key).collect()
}

fn depths(m: &Model) -> Vec<usize> {
    m.rows().iter().map(|r| r.depth).collect()
}

#[test]
fn only_expanded_branches_flatten() {
    let mut m = sample();
    assert_eq!(keys(&m), ["a", "b", "c"]);
    m.expand(&"a");
    assert_eq!(keys(&m), ["a", "a1", "a2", "sub", "b", "c"]);
    assert_eq!(depths(&m), [0, 1, 1, 1, 0, 0]);
    m.expand(&"sub");
    assert_eq!(keys(&m), ["a", "a1", "a2", "sub", "deep", "b", "c"]);
    assert_eq!(depths(&m), [0, 1, 1, 1, 2, 0, 0]);
}

#[test]
fn rows_know_their_parent_subtree_and_siblings() {
    let mut m = sample();
    m.expand_recursive(&"a");
    let rows = m.rows();
    assert_eq!(rows[1].parent, Some(0));
    assert_eq!(rows[4].parent, Some(3));
    assert_eq!(rows[0].end, 5);
    assert_eq!(rows[3].end, 5);
    assert_eq!(rows[1].end, 2);
    assert!(!rows[1].last_sibling);
    assert!(rows[3].last_sibling);
    assert!(rows[4].last_sibling);
    assert!(rows[6].last_sibling);
    assert_eq!(m.ancestors(4, 8), [0, 3]);
    assert_eq!(m.ancestors(4, 1), [3]);
}

#[test]
fn expanding_an_unloaded_branch_requests_its_children_once() {
    let mut m = sample();
    assert!(m.take_load_requests().is_empty());
    m.expand(&"b");
    assert_eq!(m.take_load_requests(), ["b"]);
    // No placeholder row: the folder waits closed until the children arrive.
    assert_eq!(keys(&m), ["a", "b", "c"]);
    assert!(m.rows()[1].loading && !m.rows()[1].expanded);
    m.collapse(&"b");
    m.expand(&"b");
    assert!(m.take_load_requests().is_empty());
    m.set_children(Some(&"b"), vec![leaf("b1")]);
    assert_eq!(keys(&m), ["a", "b", "b1", "c"]);
    assert!(m.is_loaded(&"b"));
    // Opened in the same update that delivered the children.
    assert!(m.rows()[1].expanded && !m.rows()[1].loading);
}

#[test]
fn toggling_a_pending_branch_cancels_the_open() {
    let mut m = sample();
    m.expand(&"b");
    assert!(m.rows()[1].loading);
    m.toggle_expanded(&"b");
    assert!(!m.rows()[1].loading && !m.rows()[1].expanded);
    // The late load fills the cache but does not open the folder.
    m.set_children(Some(&"b"), vec![leaf("b1")]);
    assert!(m.is_loaded(&"b"));
    assert_eq!(keys(&m), ["a", "b", "c"]);
    m.expand(&"b");
    assert_eq!(keys(&m), ["a", "b", "b1", "c"]);
}

#[test]
fn left_cancels_a_pending_open() {
    let mut m = sample();
    m.expand(&"b");
    m.select(&"b");
    assert!(m.collapse_or_parent());
    assert!(!m.rows()[1].loading);
}

#[test]
fn collapsing_an_ancestor_cancels_pending_descendants() {
    let mut m = Model::new();
    m.set_children(None, vec![dir("a")]);
    m.set_children(Some(&"a"), vec![NodeSpec::unloaded_branch("u", "u")]);
    m.expand(&"a");
    m.expand(&"u");
    assert!(m.rows()[1].loading);
    m.collapse(&"a");
    assert!(!m.is_expanded(&"u"));
    m.expand(&"a");
    assert!(!m.rows()[1].loading && !m.rows()[1].expanded);
}

#[test]
fn a_failed_load_opens_the_folder_with_the_error_row() {
    let mut m = sample();
    m.expand(&"b");
    m.set_placeholder(Some(&"b"), Some(Placeholder::Error("no".into())));
    assert!(m.rows()[1].expanded && !m.rows()[1].loading);
    assert_eq!(m.rows().len(), 4);
}

#[test]
fn recursive_expand_leaves_unloaded_children_pending() {
    let mut m = Model::new();
    m.set_children(None, vec![dir("a")]);
    m.set_children(
        Some(&"a"),
        vec![NodeSpec::unloaded_branch("u", "u"), leaf("f")],
    );
    m.expand_recursive(&"a");
    assert_eq!(keys(&m), ["a", "u", "f"]);
    assert!(m.rows()[1].loading);
    assert_eq!(m.take_load_requests(), ["u"]);
    m.set_children(Some(&"u"), vec![leaf("u1")]);
    assert_eq!(keys(&m), ["a", "u", "u1", "f"]);
}

#[test]
fn restoring_expansion_requests_unloaded_branches() {
    let mut m = sample();
    m.set_expanded(["a", "b"]);
    assert_eq!(m.take_load_requests(), ["b"]);
    assert_eq!(m.expanded().count(), 2);
}

#[test]
fn errors_and_empty_folders_show_placeholders() {
    let mut m = sample();
    m.expand(&"b");
    m.set_placeholder(Some(&"b"), Some(Placeholder::Error("no".into())));
    assert!(matches!(
        &m.rows()[2].kind,
        RowKind::Placeholder { parent: Some("b"), placeholder: Placeholder::Error(e) } if &**e == "no"
    ));
    m.set_children(Some(&"b"), vec![]);
    m.set_placeholder(Some(&"b"), Some(Placeholder::Empty));
    assert!(matches!(
        m.rows()[2].kind,
        RowKind::Placeholder {
            placeholder: Placeholder::Empty,
            ..
        }
    ));
    // Children replace it.
    m.set_children(Some(&"b"), vec![leaf("b1")]);
    assert_eq!(keys(&m), ["a", "b", "b1", "c"]);
}

#[test]
fn set_children_keeps_the_subtrees_of_kept_children() {
    let mut m = sample();
    m.expand_recursive(&"a");
    m.set_children(Some(&"a"), vec![dir("sub"), leaf("a3")]);
    assert_eq!(keys(&m), ["a", "sub", "deep", "a3", "b", "c"]);
    assert!(!m.contains(&"a1"));
}

#[test]
fn sections_do_not_indent_their_children() {
    let mut m = Model::new();
    m.set_children(
        None,
        vec![
            NodeSpec::section("staged", "Staged"),
            NodeSpec::section("unstaged", "Unstaged"),
        ],
    );
    m.set_children(Some(&"staged"), vec![dir("a")]);
    m.set_children(Some(&"a"), vec![leaf("x")]);
    m.set_expanded(["staged", "a"]);
    assert_eq!(keys(&m), ["staged", "a", "x", "unstaged"]);
    assert_eq!(depths(&m), [0, 0, 1, 0]);
    // Sections are not markable.
    m.select_all();
    assert_eq!(m.selection().marked.len(), 2);
    assert!(!m.is_marked(&"staged"));
}

#[test]
fn single_child_folders_fold_into_one_row() {
    let mut m = Model::new();
    m.set_fold_single_children(true);
    m.set_children(None, vec![dir("a")]);
    m.set_children(Some(&"a"), vec![dir("a/b")]);
    m.set_children(Some(&"a/b"), vec![dir("a/b/c")]);
    m.set_children(Some(&"a/b/c"), vec![leaf("f"), leaf("g")]);
    m.set_expanded(["a", "a/b", "a/b/c"]);
    assert_eq!(keys(&m), ["a/b/c", "f", "g"]);
    let row = &m.rows()[0];
    assert_eq!(
        row.folded.iter().map(|s| s.key).collect::<Vec<_>>(),
        ["a", "a/b"]
    );
    assert_eq!(depths(&m), [0, 1, 1]);
    // Every key of the chain finds the row.
    assert_eq!(m.row_index(&"a"), Some(0));
    assert_eq!(m.row_index(&"a/b"), Some(0));
    // A collapsed middle folder ends the chain.
    m.collapse(&"a/b");
    assert_eq!(keys(&m), ["a/b"]);
    assert_eq!(m.rows()[0].folded.len(), 1);
    // Off, nothing folds.
    m.expand(&"a/b");
    m.set_fold_single_children(false);
    assert_eq!(keys(&m), ["a", "a/b", "a/b/c", "f", "g"]);
}

#[test]
fn a_folded_folder_hands_its_selection_to_the_row() {
    let mut m = Model::new();
    m.set_fold_single_children(true);
    m.set_children(None, vec![dir("a")]);
    m.select(&"a");
    m.expand(&"a");
    // The chain grows as folders load; the row stays selected.
    m.set_children(Some(&"a"), vec![dir("b")]);
    assert_eq!(m.cursor(), Some(&"b"));
    m.expand(&"b");
    m.set_children(Some(&"b"), vec![dir("c")]);
    assert_eq!(m.selected_keys(), ["c"]);
    assert_eq!(m.rows()[0].full_label(), "a / b / c");
    // Selecting a folded folder selects its row.
    m.select(&"a");
    assert_eq!(m.cursor(), Some(&"c"));
    // Typing the outer name finds the row too.
    m.clear_selection();
    assert!(m.typeahead("a", 0));
    assert_eq!(m.cursor(), Some(&"c"));
}

#[test]
fn a_rename_or_create_breaks_the_fold() {
    let mut m = Model::new();
    m.set_fold_single_children(true);
    m.set_children(None, vec![dir("a")]);
    m.set_children(Some(&"a"), vec![dir("b")]);
    m.set_children(Some(&"b"), vec![leaf("f")]);
    m.set_expanded(["a", "b"]);
    assert_eq!(keys(&m), ["b", "f"]);
    m.begin_edit(EditTarget::Rename("b"));
    assert_eq!(keys(&m), ["a", "b", "f"]);
    assert!(m.rows()[1].editing);
    m.end_edit();
    m.begin_edit(EditTarget::Create {
        parent: Some("a"),
        branch: false,
    });
    assert!(matches!(
        m.rows()[1].kind,
        RowKind::Create { branch: false, .. }
    ));
    assert_eq!(m.rows()[1].key, None);
}

#[test]
fn creating_expands_the_parent_and_puts_the_edit_row_first() {
    let mut m = sample();
    m.begin_edit(EditTarget::Create {
        parent: Some("a"),
        branch: true,
    });
    assert!(m.is_expanded(&"a"));
    assert!(matches!(
        m.rows()[1].kind,
        RowKind::Create { branch: true, .. }
    ));
    assert_eq!(m.rows()[1].depth, 1);
    assert_eq!(m.rows()[0].end, 5);
    assert_eq!(
        m.end_edit(),
        Some(EditTarget::Create {
            parent: Some("a"),
            branch: true
        })
    );
    assert_eq!(keys(&m), ["a", "a1", "a2", "sub", "b", "c"]);
}

#[test]
fn click_toggle_and_range_selection() {
    let mut m = sample();
    m.expand(&"a");
    // rows: a a1 a2 sub b c
    m.select(&"a1");
    assert_eq!(m.cursor(), Some(&"a1"));
    assert!(m.selection().marked.is_empty());

    m.toggle_mark(&"c");
    assert_eq!(m.selected_keys(), ["a1", "c"]);
    m.toggle_mark(&"a1");
    assert_eq!(m.selected_keys(), ["c"]);

    m.select(&"a1");
    m.select_range(&"b");
    assert_eq!(m.selected_keys(), ["a1", "a2", "sub", "b"]);
    assert_eq!(m.cursor(), Some(&"b"));
    // The anchor stays, so the range can shrink.
    m.select_range(&"a2");
    assert_eq!(m.selected_keys(), ["a1", "a2"]);

    assert!(m.clear_marks());
    assert_eq!(m.selected_keys(), ["a2"]);
    assert!(!m.clear_marks());
}

#[test]
fn select_all_marks_every_visible_row() {
    let mut m = sample();
    m.expand(&"a");
    m.select_all();
    assert_eq!(m.selected_keys().len(), 6);
    assert_eq!(m.cursor(), Some(&"a"));
}

#[test]
fn collapsing_moves_marked_descendants_to_the_folder() {
    let mut m = sample();
    m.expand_recursive(&"a");
    m.select(&"a1");
    m.toggle_mark(&"deep");
    m.toggle_mark(&"c");
    assert_eq!(m.selected_keys(), ["a1", "deep", "c"]);
    m.collapse(&"a");
    assert_eq!(m.selected_keys(), ["a", "c"]);
    assert_eq!(m.cursor(), Some(&"c"));
}

#[test]
fn drag_carries_the_marked_set_only_when_the_row_is_in_it() {
    let mut m = sample();
    m.expand(&"a");
    m.select(&"a1");
    m.toggle_mark(&"a2");
    assert_eq!(m.drag_items(&"a2"), ["a1", "a2"]);
    assert_eq!(m.drag_items(&"c"), ["c"]);
}

#[test]
fn removed_nodes_leave_the_selection() {
    let mut m = sample();
    m.expand(&"a");
    m.select(&"a2");
    m.toggle_mark(&"a1");
    m.set_children(Some(&"a"), vec![leaf("a2")]);
    assert_eq!(m.cursor(), None);
    assert_eq!(m.selected_keys(), ["a2"]);
}

#[test]
fn navigation_moves_the_cursor_and_clamps() {
    let mut m = sample();
    m.expand(&"a");
    // a a1 a2 sub b c
    assert!(m.navigate(Move::Next, 4, false));
    assert_eq!(m.cursor(), Some(&"a"));
    m.navigate(Move::Next, 4, false);
    assert_eq!(m.cursor(), Some(&"a1"));
    m.navigate(Move::Previous, 4, false);
    m.navigate(Move::Previous, 4, false);
    assert_eq!(m.cursor(), Some(&"a"));
    m.navigate(Move::Last, 4, false);
    assert_eq!(m.cursor(), Some(&"c"));
    assert!(!m.navigate(Move::Next, 4, false));
    m.navigate(Move::PageUp, 4, false);
    assert_eq!(m.cursor(), Some(&"a1"));
    m.navigate(Move::PageDown, 100, false);
    assert_eq!(m.cursor(), Some(&"c"));
    m.navigate(Move::First, 4, false);
    assert_eq!(m.cursor(), Some(&"a"));
}

#[test]
fn navigation_skips_placeholders() {
    let mut m = sample();
    m.expand(&"b");
    // a b <loading> c
    m.select(&"b");
    m.navigate(Move::Next, 4, false);
    assert_eq!(m.cursor(), Some(&"c"));
    m.navigate(Move::Previous, 4, false);
    assert_eq!(m.cursor(), Some(&"b"));
}

#[test]
fn shift_navigation_extends_from_the_anchor() {
    let mut m = sample();
    m.expand(&"a");
    m.select(&"a1");
    m.navigate(Move::Next, 4, true);
    m.navigate(Move::Next, 4, true);
    assert_eq!(m.selected_keys(), ["a1", "a2", "sub"]);
    m.navigate(Move::Previous, 4, true);
    assert_eq!(m.selected_keys(), ["a1", "a2"]);
}

#[test]
fn left_collapses_then_goes_to_the_parent() {
    let mut m = sample();
    m.expand_recursive(&"a");
    m.select(&"sub");
    assert!(m.collapse_or_parent());
    assert!(!m.is_expanded(&"sub"));
    assert_eq!(m.cursor(), Some(&"sub"));
    assert!(m.collapse_or_parent());
    assert_eq!(m.cursor(), Some(&"a"));
    assert!(m.collapse_or_parent());
    assert!(!m.is_expanded(&"a"));
    // Nothing above a root.
    assert!(!m.collapse_or_parent());
}

#[test]
fn right_expands_then_goes_to_the_first_child() {
    let mut m = sample();
    m.select(&"a");
    assert!(m.expand_or_first_child());
    assert!(m.is_expanded(&"a"));
    assert_eq!(m.cursor(), Some(&"a"));
    assert!(m.expand_or_first_child());
    assert_eq!(m.cursor(), Some(&"a1"));
    // A leaf does nothing.
    assert!(!m.expand_or_first_child());
    // An empty open folder has no child to go to.
    m.set_children(Some(&"a"), vec![]);
    m.select(&"a");
    assert!(!m.expand_or_first_child());
}

#[test]
fn star_expands_the_siblings() {
    let mut m = Model::new();
    m.set_children(None, vec![dir("x"), dir("y"), leaf("z")]);
    m.set_children(Some(&"x"), vec![leaf("x1")]);
    m.set_children(Some(&"y"), vec![leaf("y1")]);
    assert!(m.expand_siblings(&"x"));
    assert_eq!(keys(&m), ["x", "x1", "y", "y1", "z"]);
    assert!(!m.expand_siblings(&"y"));
}

#[test]
fn recursive_expand_and_collapse() {
    let mut m = sample();
    m.expand_recursive(&"a");
    assert_eq!(keys(&m), ["a", "a1", "a2", "sub", "deep", "b", "c"]);
    m.select(&"deep");
    m.collapse_recursive(&"a");
    assert_eq!(keys(&m), ["a", "b", "c"]);
    assert!(!m.is_expanded(&"sub"));
    assert_eq!(m.cursor(), Some(&"a"));
}

#[test]
fn reveal_expands_the_ancestors() {
    let mut m = sample();
    assert_eq!(m.reveal(&"deep"), Some(4));
    assert!(m.is_expanded(&"a") && m.is_expanded(&"sub"));
}

#[test]
fn collapse_all_collapses_everything() {
    let mut m = sample();
    m.expand_recursive(&"a");
    m.select(&"deep");
    assert!(m.collapse_all());
    assert_eq!(keys(&m), ["a", "b", "c"]);
    assert_eq!(m.cursor(), Some(&"a"));
    assert!(!m.collapse_all());
}

#[test]
fn active_folder_is_the_open_cursor_branch_or_its_parent() {
    let mut m = sample();
    m.expand_recursive(&"a");
    m.select(&"sub");
    assert_eq!(m.active_folder_row(), Some(3));
    m.select(&"a2");
    assert_eq!(m.active_folder_row(), Some(0));
    m.select(&"c");
    assert_eq!(m.active_folder_row(), None);
}

fn named(names: &[&'static str]) -> Model {
    let mut m = Model::new();
    m.set_children(None, names.iter().copied().map(leaf).collect());
    m
}

#[test]
fn typeahead_jumps_to_the_prefix_and_grows() {
    let mut m = named(&["alpha", "Beta", "bravo", "charlie"]);
    assert!(m.typeahead("b", 0));
    assert_eq!(m.cursor(), Some(&"Beta"));
    // A longer prefix may stay on the current row, or move on.
    assert!(m.typeahead("r", 100));
    assert_eq!(m.cursor(), Some(&"bravo"));
    assert!(!m.typeahead("x", 200));
    assert_eq!(m.cursor(), Some(&"bravo"));
}

#[test]
fn typeahead_resets_after_700ms() {
    let mut m = named(&["alpha", "beta", "bravo", "charlie"]);
    m.typeahead("b", 0);
    m.typeahead("r", 700);
    assert_eq!(m.cursor(), Some(&"bravo"));
    // Past the window the buffer starts over: "c", not "brc".
    m.typeahead("c", 1401);
    assert_eq!(m.cursor(), Some(&"charlie"));
}

#[test]
fn a_repeated_character_cycles() {
    let mut m = named(&["apple", "avocado", "banana", "apricot"]);
    m.typeahead("a", 0);
    assert_eq!(m.cursor(), Some(&"apple"));
    m.typeahead("a", 100);
    assert_eq!(m.cursor(), Some(&"avocado"));
    m.typeahead("a", 200);
    assert_eq!(m.cursor(), Some(&"apricot"));
    m.typeahead("a", 300);
    assert_eq!(m.cursor(), Some(&"apple"));
}

#[test]
fn rename_selects_the_stem() {
    assert_eq!(stem_len("main.rs"), 4);
    assert_eq!(stem_len("archive.tar.gz"), 11);
    assert_eq!(stem_len(".gitignore"), 10);
    assert_eq!(stem_len("Makefile"), 8);
    assert_eq!(stem_len("é.txt"), "é".len());
}

#[test]
fn mark_unloaded_forgets_children_and_reloads_on_expand() {
    let mut m = sample();
    m.expand_recursive(&"a");
    m.take_load_requests();
    m.mark_unloaded(&"a");
    assert!(!m.contains(&"a1"));
    assert!(!m.is_loaded(&"a"));
    // `a` is still expanded, so it asks for its children again.
    assert_eq!(m.take_load_requests(), ["a"]);
}

#[test]
fn a_big_tree_flattens() {
    let mut m = TreeModel::<u32>::new();
    m.set_children(None, (0..100_000).map(|i| NodeSpec::leaf(i, "x")).collect());
    assert_eq!(m.len(), 100_000);
    m.select(&99_999);
    m.navigate(Move::First, 40, true);
    assert_eq!(m.selected_keys().len(), 100_000);
}

#[test]
fn the_expansion_digest_follows_the_expanded_set() {
    let mut m = sample();
    let empty = m.expansion_digest();
    m.expand(&"a");
    let one = m.expansion_digest();
    assert_ne!(empty, one);
    m.collapse(&"a");
    assert_eq!(m.expansion_digest(), empty);
    m.set_expanded(["a"]);
    assert_eq!(m.expansion_digest(), one);
}
