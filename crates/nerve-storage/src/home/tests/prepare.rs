use std::path::PathBuf;
use std::time::Duration;

use super::*;
use crate::home::classify_failure;

/// A shell script stands in for Node and the bundle.
#[cfg(unix)]
fn fake_migrator(directory: &Path, version: &str, body: &str) -> Migrator {
    use std::os::unix::fs::PermissionsExt;
    let node = directory.join("node");
    fs::write(
        &node,
        format!("#!/bin/sh\nif [ \"$1\" = --version ]; then echo {version}; exit 0; fi\n{body}\n"),
    )
    .unwrap();
    fs::set_permissions(&node, fs::Permissions::from_mode(0o700)).unwrap();
    Migrator {
        node,
        script: PathBuf::from("main.js"),
    }
}

fn pending_home(directory: &Path) -> PathBuf {
    let home = directory.join("home");
    fs::create_dir(&home).unwrap();
    fs::write(
        home.join("manifest.json"),
        r#"{"format":"nerve-home","version":2,"homeClass":"standard","migrations":[]}"#,
    )
    .unwrap();
    home
}

fn absent_migrator() -> Migrator {
    Migrator {
        node: PathBuf::from("/nonexistent/node"),
        script: PathBuf::from("main.js"),
    }
}

async fn prepare(home: &Path, migrator: &Migrator) -> Result<Prepared, StorageError> {
    let lock = HomeLock::try_acquire(home)?;
    Home::new(&lock)
        .prepare(
            HomeClass::Standard,
            migrator,
            |_| {},
            &CancellationToken::new(),
        )
        .await
}

#[tokio::test]
async fn a_fresh_home_needs_no_node() {
    let parent = tempfile::tempdir().unwrap();
    let home = parent.path().join("home");
    let prepared = prepare(&home, &absent_migrator()).await.unwrap();
    assert_eq!(
        prepared,
        Prepared {
            fresh: true,
            ran_steps: Vec::new(),
            unfinished: true
        }
    );
    let manifest = read_manifest(&HomePaths::new(&home)).unwrap().unwrap();
    assert_eq!(manifest.migrations.as_ref().unwrap().len(), 8);
    #[cfg(unix)]
    for (directory, mode) in DIRECTORIES {
        use std::os::unix::fs::PermissionsExt;
        let actual = fs::metadata(home.join(directory))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(actual & 0o777, mode, "{directory}");
    }

    // Again: still unfinished until credentials or a database exist.
    let again = prepare(&home, &absent_migrator()).await.unwrap();
    assert!(!again.fresh && again.unfinished);
    fs::write(home.join("data/nerve.sqlite"), "").unwrap();
    assert!(!prepare(&home, &absent_migrator()).await.unwrap().unfinished);
}

#[tokio::test]
async fn a_current_home_only_finishes_its_cleanup() {
    let parent = tempfile::tempdir().unwrap();
    let home = parent.path().join("home");
    prepare(&home, &absent_migrator()).await.unwrap();
    let work = home.join("migrations/work");
    let step = work.join("0008-dictation-settings");
    let other = work.join("unrelated");
    fs::create_dir_all(&step).unwrap();
    fs::create_dir_all(&other).unwrap();
    fs::write(home.join("migrations/last-failure.json"), "{}").unwrap();
    prepare(&home, &absent_migrator()).await.unwrap();
    assert!(step.exists(), "no marker, no scan");

    fs::write(work.join("cleanup-needed.json"), "{}").unwrap();
    prepare(&home, &absent_migrator()).await.unwrap();
    assert!(!step.exists() && other.exists());
    assert!(!home.join("migrations/last-failure.json").exists());
    assert!(!work.join("cleanup-needed.json").exists());
}

#[tokio::test]
async fn a_foreign_home_is_refused_and_untouched() {
    let parent = tempfile::tempdir().unwrap();
    fs::write(parent.path().join("notes"), "x").unwrap();
    let home = parent.path().to_path_buf();
    let error = prepare(&home.join("."), &absent_migrator())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "HOME_UNSUPPORTED");
    assert!(!home.join("manifest.json").exists());
    assert_eq!(classify_failure(&error, &home).code, "HOME_UNSUPPORTED");
}

#[cfg(unix)]
#[tokio::test]
async fn progress_and_success_come_from_the_child() {
    let parent = tempfile::tempdir().unwrap();
    let home = pending_home(parent.path());
    let migrator = fake_migrator(
        parent.path(),
        "v24.1.0",
        r#"read request
echo "$request" > "$(dirname "$0")/request"
echo '{"type":"progress","progress":{"step":"0001","description":"d","phase":"run","done":1,"total":2}}'
echo 'not json'
echo '{"type":"done","result":{}}'"#,
    );
    let lock = HomeLock::try_acquire(&home).unwrap();
    let mut seen = Vec::new();
    let prepared = Home::new(&lock)
        .prepare(
            HomeClass::Standard,
            &migrator,
            |p| seen.push(p),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(prepared.ran_steps.len(), 8);
    assert_eq!(seen[0].done, Some(1.0));
    let request: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(parent.path().join("request")).unwrap()).unwrap();
    assert_eq!(request["op"], "migrate");
    assert_eq!(request["home"], home.to_str().unwrap());
}

#[cfg(unix)]
#[tokio::test]
async fn failures_of_the_child_and_of_node_are_classified() {
    let parent = tempfile::tempdir().unwrap();
    let home = pending_home(parent.path());
    let run = async |migrator: Migrator| {
        let error = prepare(&home, &migrator).await.unwrap_err();
        let failure = classify_failure(&error, &home);
        (error.to_string(), failure)
    };

    let (message, failure) = run(fake_migrator(parent.path(), "v24.0.0", "read r; exit 3")).await;
    assert_eq!(message, "Migration worker exited unexpectedly (code 3).");
    assert_eq!(
        (failure.code.as_str(), failure.retryable),
        ("STORAGE_FAILED", true)
    );

    let (message, _) = run(fake_migrator(parent.path(), "v22.9.0", "")).await;
    assert!(
        message.starts_with("Node.js 24 or newer is required"),
        "{message}"
    );
    let (message, _) = run(absent_migrator()).await;
    assert!(message.contains("could not run"), "{message}");

    let admission =
        r#"read r; echo '{"type":"error","message":"[NERVE_HOME_ADMISSION:too_old] old"}'"#;
    let (_, failure) = run(fake_migrator(parent.path(), "v25.0.0", admission)).await;
    assert_eq!(
        (failure.code.as_str(), failure.retryable),
        ("HOME_UNSUPPORTED", false)
    );

    fs::create_dir_all(home.join("migrations")).unwrap();
    fs::write(
        home.join("migrations/last-failure.json"),
        r#"{"step":"0001-conversation-core","phase":"run","error":"e","failedAt":"t","discardable":[{"kind":"conversation","id":"c","reason":"r"}],"rollbackAvailable":true}"#,
    )
    .unwrap();
    let error = r#"read r; echo '{"type":"error","message":"bad"}'"#;
    let (message, failure) = run(fake_migrator(parent.path(), "v24.0.0", error)).await;
    assert_eq!(message, "bad");
    assert_eq!(failure.code, "MIGRATION_FAILED");
    assert_eq!(failure.step.as_deref(), Some("0001-conversation-core"));
    assert_eq!(failure.discardable.unwrap()[0].id, "c");
    assert_eq!(failure.rollback_available, Some(true));
}

#[cfg(unix)]
#[tokio::test]
async fn cancelling_kills_the_child() {
    let parent = tempfile::tempdir().unwrap();
    let home = pending_home(parent.path());
    let migrator = fake_migrator(parent.path(), "v24.0.0", "read r; exec sleep 30");
    let cancel = CancellationToken::new();
    let lock = HomeLock::try_acquire(&home).unwrap();
    let task = Home::new(&lock);
    let run = task.prepare(HomeClass::Standard, &migrator, |_| {}, &cancel);
    let stop = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
    };
    let (result, ()) = tokio::join!(run, stop);
    assert!(matches!(result, Err(StorageError::Cancelled)));
}
