use super::*;
use crate::daemon::HealthCheck;

#[test]
fn backoff_follows_the_electron_schedule_and_clamps() {
    let ms = |attempt| restart_backoff(attempt).as_millis();
    assert_eq!(ms(1), 500);
    assert_eq!(ms(3), 2000);
    assert_eq!(ms(5), 10_000);
    assert_eq!(ms(9), 10_000);
}

#[test]
fn recognises_a_home_owned_by_another_process() {
    assert!(is_home_owned_elsewhere(
        "[stderr] Error: DAEMON_LEASE_CONFLICT another daemon holds the lease"
    ));
    assert!(is_home_owned_elsewhere("[stderr] STORAGE_HOME_LOCKED"));
    assert!(!is_home_owned_elsewhere("[stderr] EADDRINUSE"));
}

#[test]
fn crash_reports_follow_the_contract_shape() {
    let home = std::env::temp_dir().join(crate::create_id("nerve-crash-test"));
    let path = write_crash_report(
        &home,
        "childExit",
        "The Nerve daemon exited with code 1.",
        json!({ "pid": 42, "exitCode": 1, "signal": null, "outputTail": "[stderr] boom" }),
    )
    .expect("written");
    assert!(path.starts_with(home.join("crashes")));
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(report["id"].as_str().unwrap().starts_with("crash_"));
    assert_eq!(report["source"], "desktop");
    assert_eq!(report["kind"], "childExit");
    assert_eq!(report["pid"], 42);
    assert_eq!(report["outputTail"], "[stderr] boom");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let _ = std::fs::remove_dir_all(&home);
}

fn check(healthy: bool, lifecycle: Option<&str>) -> HealthCheck {
    HealthCheck {
        healthy,
        outcome: if healthy { "ok" } else { "timeout" },
        status: None,
        duration_ms: 1500,
        lifecycle: lifecycle.map(str::to_string),
        error: None,
    }
}

#[test]
fn three_failed_checks_in_a_row_make_the_daemon_unhealthy() {
    let mut health = HealthTracker::default();
    assert!(!health.record(check(true, Some("ready"))));
    assert!(!health.record(check(false, None)));
    assert!(!health.record(check(false, None)));
    // A healthy check in between starts over.
    assert!(!health.record(check(true, Some("ready"))));
    assert!(!health.record(check(false, None)));
    assert!(!health.record(check(false, None)));
    assert!(health.record(check(false, None)));
    assert_eq!(health.failures.len(), UNHEALTHY_THRESHOLD);
}

#[test]
fn failed_checks_do_not_count_while_starting_or_upgrading() {
    let mut health = HealthTracker::default();
    health.record(check(true, Some("upgrading")));
    for _ in 0..5 {
        assert!(!health.record(check(false, None)));
    }
    assert!(health.failures.is_empty());
}

#[test]
fn crash_report_context_keeps_the_client_tag() {
    let home = std::env::temp_dir().join(crate::create_id("nerve-crash-test"));
    let path = write_crash_report(
        &home,
        "healthFailure",
        "stopped responding",
        json!({ "context": { "checks": [] } }),
    )
    .expect("written");
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(report["context"]["client"], "nerve-gpui");
    assert!(report["context"]["checks"].is_array());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_refused_home_is_named_by_its_marker() {
    let output =
        "[stderr] starting\n[stderr] [nerve] [NERVE_HOME_ADMISSION:too_old] old home\n[stderr] bye";
    assert_eq!(
        admission_refusal(output),
        Some("[NERVE_HOME_ADMISSION:too_old] old home")
    );
    assert_eq!(admission_refusal("[stderr] other"), None);
}
