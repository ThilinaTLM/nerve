use std::collections::HashSet;
use std::fs;

use super::super::LogBundleStore;

#[test]
fn migrates_legacy_logs_into_reconstructed_streams_once() {
    let root = tempfile::tempdir().expect("temp dir");
    let legacy = root.path().join("launch_legacy.logs.jsonl");
    fs::write(
        legacy,
        concat!(
            r#"{"seq":1,"ts":"2026-08-27T00:00:00.000Z","stream":"stdout","level":"info","line":"out"}"#,
            "\n",
            r#"{"seq":2,"ts":"2026-08-27T00:00:01.000Z","stream":"stderr","level":"error","line":"err"}"#,
            "\n",
        ),
    )
    .expect("legacy");
    let store = LogBundleStore::new(root.path());
    store.migrate_legacy("launch_legacy").expect("migrate");
    let paths = store.paths("launch_legacy").expect("paths");
    assert_eq!(fs::read_to_string(&paths.stdout).expect("stdout"), "out\n");
    assert_eq!(fs::read_to_string(&paths.stderr).expect("stderr"), "err\n");
    let events = fs::read_to_string(&paths.events).expect("events");
    assert_eq!(events.matches("\"reconstructed\"").count(), 2);
    assert!(!paths.combined.exists());
    store.migrate_legacy("launch_legacy").expect("again");
    assert_eq!(fs::read_to_string(&paths.stdout).expect("stdout"), "out\n");
}

#[test]
fn reconciles_leftovers_and_orphans() {
    let root = tempfile::tempdir().expect("temp dir");
    let store = LogBundleStore::new(root.path());
    let valid = store.initialize("launch_valid").expect("valid");
    let orphan = store.initialize("launch_orphan").expect("orphan");
    let interrupted = root.path().join(".launch_back.tombstone-1");
    fs::create_dir(&interrupted).expect("tombstone");
    let valid_ids = HashSet::from(["launch_valid".to_owned(), "launch_back".to_owned()]);
    store.reconcile(&valid_ids).expect("reconcile");
    assert!(valid.dir.exists());
    assert!(!orphan.dir.exists());
    assert!(!interrupted.exists());
    assert!(store.paths("launch_back").expect("paths").dir.exists());
    assert!(store.paths("../up").is_err());
}
