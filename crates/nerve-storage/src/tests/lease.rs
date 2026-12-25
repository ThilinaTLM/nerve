use super::*;

fn daemon() -> DaemonFile {
    DaemonFile {
        daemon_id: "daemon_1".into(),
        pid: f64::from(std::process::id()),
        host: "127.0.0.1".into(),
        port: 43967.0,
        url: "http://127.0.0.1:43967".into(),
        mobile_https: None,
        started_at: crate::time::now_iso(),
        last_heartbeat_at: None,
        crash_reported_at: None,
        crash_report_path: None,
        argv: Some(vec!["serve".into()]),
        data_dir: "/home".into(),
        version: "0.45.0".into(),
    }
}

fn read(home: &Path) -> Value {
    read_json_lossy(&home.join("daemon.json")).unwrap()
}

#[tokio::test(start_paused = true)]
async fn publish_beats_keeps_its_marks_and_close_removes() {
    let home = tempfile::tempdir().unwrap();
    let (lease, stale) = DaemonLease::claim(home.path()).unwrap();
    assert!(stale.is_empty());
    assert!(!home.path().join("daemon.json").exists());
    lease.publish(daemon()).unwrap();
    let text = fs::read_to_string(home.path().join("daemon.json")).unwrap();
    assert!(
        text.starts_with("{\n  \"daemonId\": \"daemon_1\",\n  \"pid\": "),
        "{text}"
    );
    assert!(text.contains("\"port\": 43967,\n"), "{text}");

    fs::remove_file(home.path().join("daemon.json")).unwrap();
    tokio::time::sleep(HEARTBEAT + Duration::from_millis(1)).await;
    assert!(home.path().join("daemon.json").exists());

    lease.mark_crash_reported("/report").unwrap();
    let mut again = daemon();
    again.argv = Some(vec!["other".into()]);
    lease.publish(again).unwrap();
    let written = read(home.path());
    assert_eq!(written["crashReportPath"], "/report");
    assert_eq!(written["argv"], serde_json::json!(["serve"]));

    lease.close().unwrap();
    lease.publish(daemon()).unwrap();
    tokio::time::sleep(HEARTBEAT * 2).await;
    assert!(!home.path().join("daemon.json").exists());
}

#[tokio::test]
async fn a_dead_lease_is_taken_over_and_reported_once() {
    let home = tempfile::tempdir().unwrap();
    let write = |lease: &DaemonFile| {
        fs::write(
            home.path().join("daemon.json"),
            serde_json::to_string(lease).unwrap(),
        )
        .unwrap();
    };
    write(&daemon());
    assert!(matches!(
        DaemonLease::claim(home.path()),
        Err(StorageError::LeaseConflict)
    ));

    let mut dead = daemon();
    dead.pid = 2_000_000_000.0;
    write(&dead);
    let (_, stale) = DaemonLease::claim(home.path()).unwrap();
    assert_eq!(stale[0].previous["daemonId"], "daemon_1");
    assert!(!home.path().join("daemon.json").exists());

    dead.crash_reported_at = Some(crate::time::now_iso());
    write(&dead);
    assert!(DaemonLease::claim(home.path()).unwrap().1.is_empty());

    fs::write(home.path().join("daemon.json"), "not json").unwrap();
    assert!(DaemonLease::claim(home.path()).unwrap().1.is_empty());
    assert!(!home.path().join("daemon.json").exists());
}

#[tokio::test]
async fn the_marker_of_0_34_is_reported_and_removed() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("runtime");
    fs::create_dir(&folder).unwrap();
    fs::write(
        folder.join("orchestrator-runtime.json"),
        r#"{"pid":2000000000,"startedAt":"a","lastHeartbeatAt":"b"}"#,
    )
    .unwrap();
    let (_, stale) = DaemonLease::claim(home.path()).unwrap();
    assert_eq!(stale[0].last_heartbeat_at.as_deref(), Some("b"));
    assert!(!folder.exists());
}

#[test]
fn a_lease_from_before_this_boot_is_stale_even_when_its_pid_lives() {
    let mut lease = daemon();
    lease.started_at = "2001-01-01T00:00:00.000Z".into();
    lease.last_heartbeat_at = Some("2001-01-01T17:00:00.000Z".into());
    assert!(!lease.owner_alive(|_| true));
}

#[test]
fn a_lease_refreshed_during_this_boot_defers_to_the_process_check() {
    let mut lease = daemon();
    lease.started_at = "2001-01-01T00:00:00.000Z".into();
    lease.last_heartbeat_at = Some(crate::time::now_iso());
    assert!(lease.owner_alive(|_| true));
    assert!(!lease.owner_alive(|_| false));
}

#[tokio::test]
async fn a_republish_keeps_the_mobile_listener_and_the_crash_mark() {
    let home = tempfile::tempdir().unwrap();
    let (lease, _) = DaemonLease::claim(home.path()).unwrap();
    lease.publish(daemon()).unwrap();
    let mut mobile = daemon();
    mobile.mobile_https = Some(MobileHttps {
        port: 3748.0,
        url: "https://127.0.0.1:3748".into(),
        ca_cert_url: "http://127.0.0.1:3747/api/mobile/ca.crt".into(),
    });
    lease.publish(mobile).unwrap();
    lease.mark_crash_reported("/tmp/crash.json").unwrap();
    let written = read(home.path());
    assert_eq!(written["crashReportPath"], "/tmp/crash.json");
    assert_eq!(written["mobileHttps"]["port"], 3748);
    lease.close().unwrap();
}
