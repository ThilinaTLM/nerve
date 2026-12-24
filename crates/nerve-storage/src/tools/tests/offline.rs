use std::fs;

use tempfile::tempdir;

use super::*;

/// A migrator that cannot run: a fresh home must not need it.
fn absent() -> Migrator {
    Migrator {
        node: "/nonexistent/node".into(),
        script: "/nonexistent/main.js".into(),
    }
}

#[tokio::test]
async fn a_fresh_home_is_only_written_without_dry_run() {
    let root = tempdir().unwrap();
    let home = root.path().join("home");
    let cancel = CancellationToken::new();
    let planned = migrate_offline(&home, &absent(), true, |_| {}, &cancel)
        .await
        .unwrap();
    assert!(planned.prepared.fresh);
    assert!(!home.exists());
    drop(planned);
    let done = migrate_offline(&home, &absent(), false, |_| {}, &cancel)
        .await
        .unwrap();
    assert!(done.prepared.unfinished);
    assert!(home.join("manifest.json").is_file());
}

#[tokio::test]
async fn a_dry_run_of_a_home_without_ledger_asks_the_migrator() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join("manifest.json"),
        r#"{"format":"nerve-home","version":1}"#,
    )
    .unwrap();
    let error = migrate_offline(
        root.path(),
        &absent(),
        true,
        |_| {},
        &CancellationToken::new(),
    )
    .await
    .err()
    .unwrap();
    assert!(error.to_string().contains("Node.js 24"), "{error}");
}
