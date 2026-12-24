use serde_json::json;

use super::*;

fn now() -> DateTime<Utc> {
    "2026-01-01T12:00:00Z".parse().expect("a time")
}

#[test]
fn job_times_read_relative_to_now() {
    assert_eq!(job_time("2026-01-01T12:04:00Z", now(), false), "in 4 min");
    assert_eq!(job_time("2026-01-01T09:59:00Z", now(), false), "2 h ago");
    assert_eq!(
        job_time("2026-01-01T12:00:10Z", now(), false),
        "in under a minute"
    );
    assert_eq!(job_time("2026-01-01T12:00:10Z", now(), true), "just now");
}

#[test]
fn the_run_line_shows_the_last_summary_and_the_next_run() {
    let mut job = json!({ "status": "idle" });
    assert_eq!(run_line(&job, now()), "Not run yet");
    job["lastRun"] = json!({
        "startedAt": "2026-01-01T11:55:00Z",
        "outcome": { "ok": true, "summary": "Refreshed 2 accounts" },
    });
    job["nextRun"] = json!("2026-01-01T12:05:00Z");
    assert_eq!(
        run_line(&job, now()),
        "Last run 5 min ago: Refreshed 2 accounts · Next run in 5 min"
    );
    job = json!({ "status": "running" });
    assert_eq!(run_line(&job, now()), "Running now");
}
