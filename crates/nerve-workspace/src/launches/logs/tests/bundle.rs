use std::collections::HashSet;
use std::fs;

use super::super::LogBundleStore;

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
