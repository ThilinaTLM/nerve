use chrono::{TimeZone, Utc};

use super::*;
use crate::launches::types::{PortListener, Scope};

fn definition(id: &str, order: i64) -> LaunchDefinition {
    LaunchDefinition {
        id: id.into(),
        scope: Scope {
            project_id: "p1".into(),
        },
        parent_folder_id: None,
        order,
        label: None,
        command: format!("run {id}"),
        cwd: None,
        port: None,
        run_policy: RunPolicy::Single,
    }
}

fn run(
    id: &str,
    definition: Option<&str>,
    project: &str,
    at: &str,
    status: LaunchStatus,
) -> LaunchRecord {
    LaunchRecord {
        id: id.into(),
        definition_id: definition.map(Into::into),
        name: None,
        display_name: None,
        project_id: Some(project.into()),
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

#[test]
fn labels_prefer_the_name_and_fall_back_to_the_command() {
    let mut d = definition("a", 0);
    assert_eq!(
        definition_label(&d),
        Label {
            text: "run a".into(),
            is_command: true
        }
    );
    d.label = Some("  ".into());
    assert!(definition_label(&d).is_command);
    d.label = Some("web".into());
    assert_eq!(
        definition_label(&d),
        Label {
            text: "web".into(),
            is_command: false
        }
    );
    let mut r = run(
        "r",
        None,
        "p1",
        "2026-01-01T00:00:00Z",
        LaunchStatus::Running,
    );
    assert_eq!(run_label(&r).text, "pnpm dev");
    r.name = Some("name".into());
    assert_eq!(run_label(&r).text, "name");
    r.display_name = Some("shown".into());
    assert_eq!(run_label(&r).text, "shown");
}

#[test]
fn projects_runs_under_their_definitions_newest_first() {
    let defs = [definition("b", 1), definition("a", 0)];
    let runs = [
        run(
            "r1",
            Some("a"),
            "p1",
            "2026-01-01T00:00:00Z",
            LaunchStatus::Completed,
        ),
        run(
            "r2",
            Some("a"),
            "p1",
            "2026-01-02T00:00:00Z",
            LaunchStatus::Running,
        ),
        run(
            "r3",
            None,
            "p1",
            "2026-01-03T00:00:00Z",
            LaunchStatus::Failed,
        ),
        run(
            "r4",
            None,
            "p1",
            "2026-01-04T00:00:00Z",
            LaunchStatus::Stopping,
        ),
    ];
    let p = project_launch_panel(&defs, &runs, true);
    let ids: Vec<&str> = p
        .definitions
        .iter()
        .map(|e| e.definition.id.as_str())
        .collect();
    assert_eq!(ids, ["a", "b"]);
    let a = &p.definitions[0];
    assert_eq!(
        a.runs.iter().map(|r| r.run.id.as_str()).collect::<Vec<_>>(),
        ["r2", "r1"]
    );
    assert_eq!(a.latest_run.as_ref().unwrap().id, "r2");
    assert_eq!(a.active_runs.len(), 1);
    assert!(p.definitions[1].latest_run.is_none());
    let loose: Vec<&str> = p.runs.iter().map(|r| r.run.id.as_str()).collect();
    assert_eq!(loose, ["r4", "r3"]);
    assert!(p.runs[0].can_force_kill && p.runs[0].is_active);
    assert!(p.runs[1].is_removable && !p.runs[1].is_active);
}

#[test]
fn a_run_of_another_project_does_not_join_a_definition() {
    let defs = [definition("a", 0)];
    let runs = [run(
        "r",
        Some("a"),
        "p2",
        "2026-01-01T00:00:00Z",
        LaunchStatus::Running,
    )];
    let p = project_launch_panel(&defs, &runs, true);
    assert!(p.definitions[0].runs.is_empty());
    assert_eq!(p.runs.len(), 1);
    assert!(!p.runs[0].definition_unavailable);
}

#[test]
fn linked_runs_stay_flagged_without_an_authoritative_catalog() {
    let runs = [
        run(
            "linked",
            Some("gone"),
            "p1",
            "2026-01-01T00:00:00Z",
            LaunchStatus::Completed,
        ),
        run(
            "adhoc",
            None,
            "p1",
            "2026-01-02T00:00:00Z",
            LaunchStatus::Completed,
        ),
    ];
    let p = project_launch_panel(&[], &runs, false);
    let flags: Vec<(&str, bool)> = p
        .runs
        .iter()
        .map(|r| (r.run.id.as_str(), r.definition_unavailable))
        .collect();
    assert_eq!(flags, [("adhoc", false), ("linked", true)]);
}

#[test]
fn unknown_statuses_are_neither_active_nor_removable() {
    let status: LaunchStatus = serde_json::from_str("\"levitating\"").unwrap();
    assert_eq!(status, LaunchStatus::Unknown);
    assert!(!status.is_active() && !status.is_removable());
    let timed_out: LaunchStatus = serde_json::from_str("\"timed_out\"").unwrap();
    assert!(timed_out.is_removable());
}

#[test]
fn ports_are_optional_tcp_ports() {
    assert_eq!(parse_port(""), Ok(None));
    assert_eq!(parse_port(" 3000 "), Ok(Some(3000)));
    assert_eq!(parse_port("0"), Err(()));
    assert_eq!(parse_port("65536"), Err(()));
    assert_eq!(parse_port("-1"), Err(()));
    assert_eq!(parse_port("80a"), Err(()));
    assert!(is_valid_port(None) && is_valid_port(Some(65_535)) && !is_valid_port(Some(0)));
}

#[test]
fn the_definition_request_trims_and_omits_empty_optionals() {
    let request =
        definition_request("  web ", " pnpm dev  ", "  ", "", RunPolicy::Concurrent).unwrap();
    assert_eq!(
        request.json(),
        serde_json::json!({ "command": "pnpm dev", "label": "web", "runPolicy": "concurrent" })
    );
    let full = definition_request("", "x", " apps/web ", "3000", RunPolicy::Single).unwrap();
    assert_eq!(
        full.json(),
        serde_json::json!({ "command": "x", "cwd": "apps/web", "port": 3000, "runPolicy": "single" })
    );
    assert!(definition_request("n", "   ", "", "", RunPolicy::Single).is_none());
    assert!(definition_request("n", "x", "", "99999", RunPolicy::Single).is_none());
}

#[test]
fn names_the_processes_holding_the_port() {
    let listener = |pid, name: Option<&str>| PortListener {
        protocol: "tcp".into(),
        address: "0.0.0.0".into(),
        port: 3000,
        pid,
        identity: format!("id{pid}"),
        process_name: name.map(Into::into),
    };
    let mut conflict = PortConflict {
        definition: definition("a", 0),
        port: 3000,
        listeners: vec![listener(10, Some("node")), listener(10, Some("node"))],
    };
    assert_eq!(
        port_conflict_description(&conflict),
        "node (PID 10) is listening on TCP port 3000. Terminate it and run this launch?"
    );
    conflict.listeners.push(listener(11, None));
    assert_eq!(
        port_conflict_description(&conflict),
        "node (PID 10), Process (PID 11) is listening on TCP port 3000. Terminate them and run this launch?"
    );
}

#[test]
fn run_times_are_compact() {
    let now = Utc.with_ymd_and_hms(2026, 12, 20, 18, 0, 0).unwrap();
    let today = Utc.with_ymd_and_hms(2026, 12, 20, 15, 4, 5).unwrap();
    let before = Utc.with_ymd_and_hms(2026, 12, 3, 9, 7, 0).unwrap();
    assert_eq!(format_run_time(&today, &now), "3:04:05 PM");
    assert_eq!(format_run_time(&before, &now), "Dec 3, 9:07 AM");
    // The same day number a year earlier is not today.
    let last_year = Utc.with_ymd_and_hms(2025, 12, 20, 15, 4, 5).unwrap();
    assert_eq!(format_run_time(&last_year, &now), "Dec 20, 3:04 PM");
    assert_eq!(run_time_label("not a time"), "not a time");
}

#[test]
fn status_titles_include_the_exit_code() {
    let mut r = run("r", None, "p", "2026-01-01T00:00:00Z", LaunchStatus::Failed);
    r.exit_code = Some(2);
    assert_eq!(
        status_title(Some(LaunchStatus::Failed), Some(&r)),
        "Failed (exit code 2)"
    );
    assert_eq!(
        status_title(Some(LaunchStatus::Running), Some(&r)),
        "Running"
    );
    assert_eq!(status_title(None, None), "Not run yet");
}
