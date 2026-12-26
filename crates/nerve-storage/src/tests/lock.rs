use super::*;

fn home() -> (tempfile::TempDir, PathBuf) {
    let parent = tempfile::tempdir().unwrap();
    let home = parent.path().join("home");
    (parent, home)
}

fn write_lock(home: &Path, pid: u32, acquired_at: &str) {
    let text = format!(
        "{{\"format\":\"{FORMAT}\",\"version\":1,\"pid\":{pid},\"token\":\"other\",\"acquiredAt\":\"{acquired_at}\"}}\n"
    );
    fs::write(lock_path(home), text).unwrap();
}

fn refused(home: &Path) -> String {
    HomeLock::try_acquire(home).unwrap_err().to_string()
}

/// A process that exists and is not this one.
#[cfg(unix)]
const LIVE: u32 = 1;

#[test]
fn the_lock_is_a_sibling_with_the_released_document() {
    let (_parent, home) = home();
    let mut spelled = home.clone().into_os_string();
    spelled.push("//");
    let lock = HomeLock::try_acquire(Path::new(&spelled)).unwrap();
    assert_eq!(lock.path(), lock_path(&home));
    assert_eq!(
        lock.path().to_str().unwrap(),
        format!("{}.startup.lock", home.display())
    );
    assert_eq!(lock_path(Path::new("/")), PathBuf::from("/.startup.lock"));

    let text = fs::read_to_string(lock.path()).unwrap();
    let value: Value = serde_json::from_str(&text).unwrap();
    assert!(text.ends_with("}\n"));
    assert!(text.starts_with(&format!(
        "{{\"format\":\"{FORMAT}\",\"version\":1,\"pid\":{},\"token\":",
        std::process::id()
    )));
    assert_eq!(value["token"].as_str().unwrap().len(), 36);

    // The same process holds it: a second caller waits like any other.
    assert_eq!(
        refused(&home),
        format!(
            "Nerve storage is locked by live process {}.",
            std::process::id()
        )
    );
    let path = lock.path().to_path_buf();
    drop(lock);
    assert!(!path.exists());
}

#[test]
fn a_dead_or_pre_boot_owner_is_reclaimed_and_a_newer_lock_is_kept() {
    let (_parent, home) = home();
    write_lock(&home, 2_000_000_000, &crate::time::now_iso());
    drop(HomeLock::try_acquire(&home).unwrap());

    // Alive, but recorded before this boot.
    write_lock(&home, std::process::id(), "2001-01-01T00:00:00.000Z");
    let lock = HomeLock::try_acquire(&home).unwrap();
    write_lock(&home, std::process::id(), &crate::time::now_iso());
    drop(lock);
    assert!(lock_path(&home).exists());
}

#[test]
fn an_unreadable_lock_is_never_reclaimed() {
    let (_parent, home) = home();
    for text in ["", "{", "123", "{\"format\":\"other\"}"] {
        fs::write(lock_path(&home), text).unwrap();
        assert!(
            refused(&home).starts_with("Nerve storage has an unreadable lock"),
            "{text}"
        );
    }
    // Not JSON but a number: the bare pid of an old release.
    fs::write(lock_path(&home), format!("0{}.", std::process::id())).unwrap();
    assert!(refused(&home).starts_with("Nerve storage is locked by live process"));
    fs::write(lock_path(&home), "02000000000.").unwrap();
    drop(HomeLock::try_acquire(&home).unwrap());
}

#[cfg(unix)]
#[test]
fn a_live_daemon_refuses_the_lock() {
    let (_parent, home) = home();
    fs::create_dir(&home).unwrap();
    let lease = |pid: u32| {
        format!(
            "{{\"daemonId\":\"daemon_1\",\"pid\":{pid},\"host\":\"h\",\"port\":1,\"url\":\"http://h\",\"startedAt\":\"{}\",\"dataDir\":\"d\",\"version\":\"v\"}}",
            crate::time::now_iso()
        )
    };
    fs::write(home.join("daemon.json"), lease(LIVE)).unwrap();
    assert_eq!(
        refused(&home),
        "A live Nerve daemon (1) is using this home."
    );
    assert!(!lock_path(&home).exists());

    fs::write(home.join("daemon.json"), lease(std::process::id())).unwrap();
    drop(HomeLock::try_acquire(&home).unwrap());
}

#[tokio::test(start_paused = true)]
async fn waiting_ends_at_the_timeout_or_when_cancelled() {
    let (_parent, home) = home();
    let _held = HomeLock::try_acquire(&home).unwrap();
    let cancel = CancellationToken::new();
    let started = tokio::time::Instant::now();
    let error = HomeLock::acquire(&home, STARTUP_TIMEOUT, &cancel).await;
    assert!(matches!(error, Err(StorageError::HomeLocked(_))));
    assert_eq!(started.elapsed(), STARTUP_TIMEOUT);

    cancel.cancel();
    let error = HomeLock::acquire(&home, STARTUP_TIMEOUT, &cancel).await;
    assert!(matches!(error, Err(StorageError::Cancelled)));
}
