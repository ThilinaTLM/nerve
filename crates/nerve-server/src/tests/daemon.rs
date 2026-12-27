use super::*;

#[tokio::test]
async fn a_capped_stop_releases_the_home_unless_it_failed() {
    for failed in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let (lease, _) = DaemonLease::claim(home.path()).unwrap();
        let file = DaemonFile {
            daemon_id: "daemon_1".into(),
            pid: f64::from(std::process::id()),
            host: "127.0.0.1".into(),
            port: 1.0,
            url: "http://127.0.0.1:1".into(),
            mobile_https: None,
            started_at: "2026-01-01T00:00:00.000Z".into(),
            last_heartbeat_at: None,
            crash_reported_at: None,
            crash_report_path: None,
            argv: None,
            data_dir: home.path().display().to_string(),
            version: VERSION.to_owned(),
        };
        lease.publish(file).unwrap();
        let stop = Stop::default();
        if failed {
            stop.fatal("broken".to_owned());
        }
        release_at_cap(&stop, &lease, &Steps::default());
        assert_eq!(home.path().join("daemon.json").exists(), failed);
    }
}
