use super::*;
use crate::launches::projection::project_launch_panel;
use crate::launches::types::{LaunchDefinition, Scope};

fn definition(policy: RunPolicy) -> LaunchDefinition {
    LaunchDefinition {
        id: "d".into(),
        scope: Scope {
            project_id: "p".into(),
        },
        parent_folder_id: None,
        order: 0,
        label: Some("web".into()),
        command: "pnpm dev".into(),
        cwd: Some("apps/web".into()),
        port: Some(3000),
        run_policy: policy,
    }
}

fn run(id: &str, at: &str, status: LaunchStatus) -> LaunchRecord {
    LaunchRecord {
        id: id.into(),
        definition_id: Some("d".into()),
        name: None,
        display_name: None,
        project_id: Some("p".into()),
        cwd: "/w".into(),
        command: "pnpm dev".into(),
        status,
        started_at: at.into(),
        finished_at: None,
        error: None,
        exit_code: None,
        signal: None,
        restart_root_launch_id: None,
    }
}

fn entry(policy: RunPolicy, runs: &[LaunchRecord]) -> DefinitionEntry {
    project_launch_panel(&[definition(policy)], runs, true)
        .definitions
        .remove(0)
}

fn labels(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .map(|item| match item {
            Item::Action { label, .. } | Item::Header(label) => label.as_str(),
            Item::Separator => "-",
        })
        .collect()
}

fn find<'a>(items: &'a [Item], wanted: &str) -> &'a Item {
    items
        .iter()
        .find(|i| matches!(i, Item::Action { label, .. } if label == wanted))
        .unwrap_or_else(|| panic!("no {wanted} in {:?}", labels(items)))
}

fn disabled(item: &Item) -> bool {
    matches!(item, Item::Action { disabled: true, .. })
}

#[test]
fn a_saved_launch_that_never_ran_offers_run_and_management() {
    let e = entry(RunPolicy::Single, &[]);
    let view = entry_view(&e);
    assert_eq!(view.status, None);
    assert!(view.can_start);
    assert_eq!(view.tooltip, "pnpm dev\napps/web\nTCP port 3000");
    assert_eq!(
        labels(&definition_menu(&e, &Capabilities::ALL)),
        [
            "Run launch",
            "-",
            "Edit launch",
            "Duplicate launch",
            "Delete launch",
            "-",
            "Copy command",
            "Copy working directory"
        ]
    );
}

#[test]
fn a_running_single_launch_restarts_and_stops_but_does_not_start_again() {
    let e = entry(
        RunPolicy::Single,
        &[run("r1", "2026-01-01T00:00:00Z", LaunchStatus::Running)],
    );
    let items = definition_menu(&e, &Capabilities::ALL);
    let names = labels(&items);
    assert!(names.contains(&"Open logs") && names.contains(&"Restart") && names.contains(&"Stop"));
    assert!(!names.contains(&"Run launch"));
    assert_eq!(
        find(&items, "Stop"),
        &Item::Action {
            label: "Stop".into(),
            icon: Some(IconName::Square),
            disabled: false,
            destructive: false,
            shortcut: None,
            action: Action::Stop(vec!["r1".into()]),
        }
    );
}

#[test]
fn a_concurrent_launch_starts_another_run_and_a_stopping_one_offers_force_kill() {
    let e = entry(
        RunPolicy::Concurrent,
        &[run("r1", "2026-01-01T00:00:00Z", LaunchStatus::Stopping)],
    );
    let items = definition_menu(&e, &Capabilities::ALL);
    assert!(!disabled(find(&items, "Start another run")));
    assert!(matches!(
        find(&items, "Force kill"),
        Item::Action { destructive: true, action: Action::ForceKill(id), .. } if id == "r1"
    ));
    assert!(!labels(&items).contains(&"Stop"));
}

#[test]
fn old_finished_runs_can_be_cleaned_up_but_the_latest_stays() {
    let e = entry(
        RunPolicy::Single,
        &[
            run("old", "2026-01-01T00:00:00Z", LaunchStatus::Completed),
            run("older", "2025-12-01T00:00:00Z", LaunchStatus::Failed),
            run("latest", "2026-01-02T00:00:00Z", LaunchStatus::Completed),
        ],
    );
    let items = definition_menu(&e, &Capabilities::ALL);
    assert!(matches!(
        find(&items, "Clean up runs"),
        Item::Action { action: Action::CleanUpRuns(ids), .. } if ids == &["old", "older"]
    ));
}

#[test]
fn capabilities_disable_their_actions() {
    let e = entry(RunPolicy::Single, &[]);
    let items = definition_menu(&e, &Capabilities::default());
    for name in ["Run launch", "Edit launch", "Delete launch", "Copy command"] {
        assert!(disabled(find(&items, name)), "{name}");
    }
}

#[test]
fn the_bulk_menu_counts_what_each_action_applies_to() {
    let idle = entry(RunPolicy::Single, &[]);
    let running = entry(
        RunPolicy::Single,
        &[run("r1", "2026-01-01T00:00:00Z", LaunchStatus::Running)],
    );
    let items = bulk_menu(&[&idle, &running], &Capabilities::ALL);
    assert_eq!(
        labels(&items),
        [
            "Run 1 launch",
            "Restart 1 launch",
            "Stop 1 launch",
            "-",
            "Delete 2 launches"
        ]
    );
}

#[test]
fn the_move_menu_disables_where_the_rows_already_are() {
    let folders = [
        FolderOption {
            id: "f1".into(),
            label: "Apps".into(),
        },
        FolderOption {
            id: "f2".into(),
            label: "Apps / Web".into(),
        },
    ];
    let menu = MoveMenu {
        disabled: false,
        entries: vec![EntryRef::definition("d")],
        folders: &folders,
        current_folder: Some(Some("f1".into())),
        step: Some(StepMenu {
            entry: EntryRef::definition("d"),
            up: false,
            down: true,
        }),
    };
    let items = move_menu(&menu);
    assert_eq!(
        labels(&items),
        [
            "Move to",
            "Top level",
            "Apps",
            "Apps / Web",
            "-",
            "Move up",
            "Move down"
        ]
    );
    assert!(!disabled(find(&items, "Top level")));
    assert!(disabled(find(&items, "Apps")));
    assert!(disabled(find(&items, "Move up")) && !disabled(find(&items, "Move down")));
    let top = MoveMenu {
        current_folder: Some(None),
        step: None,
        ..menu
    };
    assert!(disabled(find(&move_menu(&top), "Top level")));
}

#[test]
fn only_an_empty_folder_can_be_deleted() {
    let moves = MoveMenu {
        disabled: false,
        entries: vec![EntryRef::folder("f")],
        folders: &[],
        current_folder: None,
        step: None,
    };
    let full = folder_menu("f", false, &Capabilities::ALL, &moves);
    assert!(disabled(find(&full, "Delete empty folder")));
    assert!(!disabled(find(&full, "Rename folder")));
    let empty = folder_menu("f", true, &Capabilities::ALL, &moves);
    assert!(!disabled(find(&empty, "Delete empty folder")));
}

#[test]
fn run_rows_offer_save_for_ad_hoc_runs_and_remove_for_finished_ones() {
    let ad_hoc = project_launch_panel(
        &[],
        &[run("r", "2026-01-01T00:00:00Z", LaunchStatus::Failed)],
        true,
    )
    .runs
    .remove(0);
    let items = run_menu(&ad_hoc, &Capabilities::ALL);
    assert!(labels(&items).contains(&"Save as launch"));
    assert!(labels(&items).contains(&"Remove run"));
    assert!(!labels(&items).contains(&"Run again"));
    let active = project_launch_panel(
        &[],
        &[run("r", "2026-01-01T00:00:00Z", LaunchStatus::Running)],
        true,
    )
    .runs
    .remove(0);
    let items = run_menu(&active, &Capabilities::ALL);
    assert!(labels(&items).contains(&"Stop"));
    assert!(!labels(&items).contains(&"Remove run"));
}
