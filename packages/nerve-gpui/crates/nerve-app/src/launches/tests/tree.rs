use super::*;
use crate::launches::types::{LaunchDefinition, LaunchRecord, LaunchStatus, RunPolicy, Scope};

fn folder(id: &str, parent: Option<&str>, order: i64) -> LaunchFolder {
    LaunchFolder {
        id: id.into(),
        label: id.into(),
        parent_folder_id: parent.map(Into::into),
        order,
    }
}

fn run(id: &str) -> LaunchRecord {
    LaunchRecord {
        id: id.into(),
        definition_id: None,
        name: None,
        display_name: None,
        project_id: None,
        cwd: "/".into(),
        command: "x".into(),
        status: LaunchStatus::Running,
        started_at: "2026-01-01T00:00:00Z".into(),
        finished_at: None,
        error: None,
        exit_code: None,
        signal: None,
        restart_root_launch_id: None,
    }
}

fn entry(id: &str, parent: Option<&str>, order: i64) -> DefinitionEntry {
    let active_runs = if id == "d2" {
        vec![run("r1"), run("r2")]
    } else {
        Vec::new()
    };
    DefinitionEntry {
        definition: LaunchDefinition {
            id: id.into(),
            scope: Scope {
                project_id: "p".into(),
            },
            parent_folder_id: parent.map(Into::into),
            order,
            label: None,
            command: id.into(),
            cwd: None,
            port: None,
            run_policy: RunPolicy::Single,
        },
        runs: Vec::new(),
        active_runs,
        latest_run: None,
    }
}

fn d(id: &str) -> EntryRef {
    EntryRef::definition(id)
}

fn f(id: &str) -> EntryRef {
    EntryRef::folder(id)
}

/// root: fA(0){ d1(0), fB(1) }, d2 in fA(5), d3(2)
fn tree() -> Vec<TreeNode> {
    build_launch_tree(
        &[folder("fB", Some("fA"), 1), folder("fA", None, 0)],
        &[
            entry("d3", None, 2),
            entry("d1", Some("fA"), 0),
            entry("d2", Some("fA"), 5),
        ],
    )
}

fn ids(nodes: &[TreeNode]) -> Vec<&str> {
    nodes.iter().map(TreeNode::id).collect()
}

#[test]
fn builds_mixed_ordered_siblings_and_counts_descendant_activity() {
    let tree = tree();
    assert_eq!(ids(&tree), ["fA", "d3"]);
    let TreeNode::Folder {
        children,
        active_count,
        ..
    } = &tree[0]
    else {
        panic!("a folder")
    };
    assert_eq!(ids(children), ["d1", "fB", "d2"]);
    // d2 has two active runs but is one active configuration.
    assert_eq!(*active_count, 1);
}

#[test]
fn unknown_parents_fall_back_to_the_top_level() {
    let tree = build_launch_tree(
        &[folder("f", Some("gone"), 0)],
        &[entry("d", Some("gone"), 1)],
    );
    assert_eq!(ids(&tree), ["f", "d"]);
}

#[test]
fn a_folder_cycle_does_not_loop() {
    let tree = build_launch_tree(&[folder("a", Some("b"), 0), folder("b", Some("a"), 0)], &[]);
    assert!(tree.is_empty());
}

#[test]
fn flattens_in_tree_order() {
    let tree = tree();
    let flat: Vec<&str> = flatten_launch_tree(&tree).iter().map(|n| n.id()).collect();
    assert_eq!(flat, ["fA", "d1", "fB", "d2", "d3"]);
}

#[test]
fn plans_before_and_after_anchors_and_detects_noops() {
    let tree = tree();
    let before = plan_launch_moves(&tree, &[d("d3")], Some(&f("fA")), DropZone::Before).unwrap();
    assert_eq!(
        before,
        MovePlan {
            destination_folder_id: None,
            before_sibling: Some(f("fA")),
            entries: vec![d("d3")],
            noop: false,
        }
    );
    let after = plan_launch_moves(&tree, &[d("d3")], Some(&f("fA")), DropZone::After).unwrap();
    assert!(after.noop);
    // Before the first child of an open folder: the slot below its header.
    let first = plan_launch_moves(&tree, &[d("d3")], Some(&d("d1")), DropZone::Before).unwrap();
    assert_eq!(first.destination_folder_id.as_deref(), Some("fA"));
    assert_eq!(first.before_sibling, Some(d("d1")));
}

#[test]
fn inside_appends_and_the_root_drop_targets_the_top_level() {
    let tree = tree();
    let inside = plan_launch_moves(&tree, &[d("d3")], Some(&f("fA")), DropZone::Inside).unwrap();
    assert_eq!(inside.destination_folder_id.as_deref(), Some("fA"));
    assert_eq!(inside.before_sibling, None);
    assert!(
        plan_launch_moves(&tree, &[d("d3")], None, DropZone::Inside)
            .unwrap()
            .noop
    );
    let top = plan_launch_moves(&tree, &[d("d1")], None, DropZone::Inside).unwrap();
    assert_eq!(top.destination_folder_id, None);
    // A definition cannot contain anything.
    assert!(plan_launch_moves(&tree, &[d("d3")], Some(&d("d1")), DropZone::Inside).is_none());
}

#[test]
fn rejects_invalid_placements() {
    let tree = tree();
    // A folder into its own subtree.
    assert!(plan_launch_moves(&tree, &[f("fA")], Some(&f("fB")), DropZone::Inside).is_none());
    // Next to a child of itself.
    assert!(plan_launch_moves(&tree, &[f("fA")], Some(&d("d1")), DropZone::After).is_none());
    // Onto itself.
    assert!(plan_launch_moves(&tree, &[d("d1")], Some(&d("d1")), DropZone::After).is_none());
    assert!(plan_launch_moves(&tree, &[], None, DropZone::Inside).is_none());
    // A target that is not in the tree.
    assert!(plan_launch_moves(&tree, &[d("d1")], Some(&d("gone")), DropZone::After).is_none());
}

#[test]
fn moves_several_entries_in_tree_order_before_one_anchor() {
    let tree = tree();
    let plan =
        plan_launch_moves(&tree, &[d("d3"), d("d1")], Some(&d("d2")), DropZone::Before).unwrap();
    assert_eq!(
        plan,
        MovePlan {
            destination_folder_id: Some("fA".into()),
            before_sibling: Some(d("d2")),
            entries: vec![d("d1"), d("d3")],
            noop: false,
        }
    );
    // Landing next to each other where they already are changes nothing.
    let same =
        plan_launch_moves(&tree, &[d("d1"), f("fB")], Some(&d("d2")), DropZone::Before).unwrap();
    assert!(same.noop);
}

#[test]
fn a_moved_folder_carries_its_selected_descendants() {
    let tree = tree();
    let plan = plan_launch_moves(&tree, &[f("fA"), d("d1")], None, DropZone::Inside).unwrap();
    assert_eq!(plan.entries, vec![f("fA")]);
}

#[test]
fn step_targets_are_the_neighbouring_sibling() {
    let tree = tree();
    assert_eq!(
        launch_step_target(&tree, &d("d1"), false),
        Some((f("fB"), DropZone::After))
    );
    assert_eq!(
        launch_step_target(&tree, &d("d2"), true),
        Some((f("fB"), DropZone::Before))
    );
    assert_eq!(launch_step_target(&tree, &f("fA"), true), None);
    assert_eq!(launch_step_target(&tree, &d("d3"), false), None);
}

#[test]
fn folder_options_are_paths_and_can_skip_a_subtree() {
    let tree = build_launch_tree(
        &[
            folder("apps", None, 0),
            folder("web", Some("apps"), 0),
            folder("tools", None, 1),
        ],
        &[],
    );
    let labels: Vec<String> = launch_folder_options(&tree, None)
        .into_iter()
        .map(|o| o.label)
        .collect();
    assert_eq!(labels, ["apps", "apps / web", "tools"]);
    let labels: Vec<String> = launch_folder_options(&tree, Some("apps"))
        .into_iter()
        .map(|o| o.label)
        .collect();
    assert_eq!(labels, ["tools"]);
    assert_eq!(
        folder_subtree_ids(&tree, "apps"),
        ["apps", "web"].into_iter().map(String::from).collect()
    );
}
