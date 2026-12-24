use super::*;

#[test]
fn writes_a_report_the_old_schema_reads_and_prunes_it_by_age() {
    let home = tempfile::tempdir().unwrap();
    let crash = Crash::new(DaemonCrashReportKind::StartupError, "Daemon startup failed")
        .error("port in use");
    let path = write(home.path(), crash).unwrap();
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(name.contains("-crash_") && !name.contains(':'), "{name}");
    let report: DaemonCrashReport = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(report.runtime.unwrap().node, "n/a");
    assert_eq!(report.error.unwrap().message, "port in use");

    prune(home.path(), 14).unwrap();
    assert!(path.exists());
    std::thread::sleep(Duration::from_millis(20));
    prune(home.path(), 0).unwrap();
    assert!(!directory(home.path()).exists());
}
