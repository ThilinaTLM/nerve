use serde_json::json;

use super::*;

fn run(status: &str, required: bool) -> Run {
    serde_json::from_value(json!({
        "name": "build", "status": status, "conclusion": null, "required": required,
    }))
    .unwrap()
}

#[test]
fn run_states_fall_into_groups() {
    assert_eq!(group(&run("success", false)), Group::Passed);
    assert_eq!(group(&run("SKIPPED", false)), Group::Skipped);
    assert_eq!(group(&run("failure", false)), Group::Failed);
    assert_eq!(group(&run("startup_failure", false)), Group::Failed);
    assert_eq!(group(&run("in_progress", false)), Group::Running);
    assert_eq!(group(&run("queued", false)), Group::Queued);
}

#[test]
fn summary_headline_prefers_failures() {
    let runs = [
        run("success", false),
        run("failure", true),
        run("queued", true),
    ];
    let s = summarize(&runs);
    assert_eq!(s.headline, "1 check failing");
    assert_eq!(s.complete, 2);
    assert_eq!(s.required_not_passing, 2);
    assert_eq!(summarize(&runs[..1]).headline, "All checks passed");
    assert_eq!(
        summarize(&[run("in_progress", false), run("queued", false)]).headline,
        "2 checks running"
    );
    assert_eq!(summarize(&[]).headline, "No checks reported");
}

#[test]
fn runs_are_listed_by_group_failing_first() {
    let runs = ["success", "skipped", "queued", "failure", "in_progress"].map(|s| run(s, false));
    let groups: Vec<Group> = by_group(&runs).into_iter().map(|(g, _)| g).collect();
    assert_eq!(groups, GROUP_ORDER);
}

#[test]
fn queued_checks_are_counted_apart_from_running_ones() {
    let runs = ["success", "queued", "in_progress", "pending"].map(|s| run(s, false));
    let checks: GithubChecksSummary = serde_json::from_value(json!({
        "status": "pending", "total": 4, "passed": 1, "failed": 0, "pending": 3, "runs": runs,
    }))
    .unwrap();
    assert_eq!(unfinished(&checks), (1, 2));
    assert_eq!(breakdown(&checks), "1 running, 2 queued, 1 passed");
}

#[test]
fn durations_format_and_clamp() {
    assert_eq!(format_duration(9), "9s");
    assert_eq!(format_duration(61), "1m 01s");
    assert_eq!(format_duration(3_700), "1h 01m");
    let mut r = run("success", false);
    assert_eq!(run_seconds(&r, 0), None);
    r.started_at = Some("2026-01-01T00:00:00Z".into());
    r.completed_at = Some("2026-01-01T00:01:05Z".into());
    assert_eq!(run_seconds(&r, 0), Some(65));
    r.completed_at = None;
    let start = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    assert_eq!(run_seconds(&r, start + 30_000), Some(30));
}

#[test]
fn checks_that_only_wait_for_a_runner_are_not_called_running() {
    let headline = |states: &[&str]| {
        let runs: Vec<Run> = states.iter().map(|s| run(s, false)).collect();
        summarize(&runs).headline
    };
    assert_eq!(headline(&["queued", "success"]), "1 check queued");
    assert_eq!(headline(&["queued", "in_progress"]), "2 checks running");
}
