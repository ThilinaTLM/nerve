use super::*;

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
