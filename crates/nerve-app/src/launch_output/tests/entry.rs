use super::*;
use crate::launches::types::LaunchStatus;

fn run(id: &str, at: &str) -> LaunchRecord {
    LaunchRecord {
        id: id.into(),
        definition_id: None,
        name: None,
        display_name: None,
        project_id: None,
        cwd: "/w".into(),
        command: "pnpm dev".into(),
        status: LaunchStatus::Running,
        started_at: at.into(),
        finished_at: None,
        error: None,
        exit_code: None,
        signal: None,
        restart_root_launch_id: None,
    }
}

#[test]
fn saved_launches_share_a_tab_per_project() {
    let mut a = run("launch_1", "2026-01-01T00:00:00Z");
    a.definition_id = Some("launchdef_x".into());
    a.project_id = Some("proj_1".into());
    let mut b = a.clone();
    b.id = "launch_2".into();
    let mut other = a.clone();
    other.project_id = Some("proj_2".into());
    assert_eq!(entry_id(&a), "definition:proj_1:launchdef_x");
    assert_eq!(entry_id(&a), entry_id(&b));
    assert_ne!(entry_id(&a), entry_id(&other));
}

#[test]
fn a_restart_chain_shares_its_root_and_a_lone_run_is_its_own_entry() {
    let lone = run("launch_1", "2026-01-01T00:00:00Z");
    assert_eq!(entry_id(&lone), "launch_1");
    let mut restarted = run("launch_2", "2026-01-01T00:01:00Z");
    restarted.restart_root_launch_id = Some("launch_1".into());
    assert_eq!(entry_id(&restarted), "launch_1");
}

#[test]
fn ids_are_uri_encoded_like_the_web() {
    assert_eq!(encode_component("a b/ü"), "a%20b%2F%C3%BC");
    assert_eq!(encode_component("proj_1-x.y"), "proj_1-x.y");
}

#[test]
fn the_selected_run_wins_over_the_newest() {
    let first = run("launch_1", "2026-01-01T00:00:00Z");
    let mut second = run("launch_2", "2026-01-01T00:01:00Z");
    second.restart_root_launch_id = Some("launch_1".into());
    let runs = vec![first, second];
    let ids = |runs: Vec<&LaunchRecord>| runs.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(entry_runs(&runs, "launch_1")), ["launch_2", "launch_1"]);
    assert_eq!(shown_run(&runs, "launch_1", None).unwrap().id, "launch_2");
    assert_eq!(
        shown_run(&runs, "launch_1", Some("launch_1")).unwrap().id,
        "launch_1"
    );
    // A selection that is gone falls back to the newest.
    assert_eq!(
        shown_run(&runs, "launch_1", Some("launch_9")).unwrap().id,
        "launch_2"
    );
    assert!(shown_run(&runs, "launch_7", None).is_none());
}

#[test]
fn only_an_earlier_run_stays_selected() {
    let first = run("launch_1", "2026-01-01T00:00:00Z");
    let mut second = run("launch_2", "2026-01-01T00:01:00Z");
    second.restart_root_launch_id = Some("launch_1".into());
    let unrelated = run("launch_3", "2026-01-01T00:02:00Z");
    let mut runs = vec![first.clone(), second.clone(), unrelated];
    let latest = selection(&runs, &second);
    let earlier = selection(&runs, &first);
    assert_eq!(latest, None);
    assert_eq!(earlier.as_deref(), Some("launch_1"));

    // A restart moves the tab on the newest run, not the one on an earlier.
    let mut third = run("launch_4", "2026-01-01T00:03:00Z");
    third.restart_root_launch_id = Some("launch_1".into());
    runs.push(third.clone());
    let shown = |selected: Option<String>| {
        let run = shown_run(&runs, "launch_1", selected.as_deref());
        run.unwrap().id.clone()
    };
    assert_eq!(shown(latest), "launch_4");
    assert_eq!(shown(earlier), "launch_1");

    // A run read before the model lists it.
    assert_eq!(selection(&[first], &third), None);
}
