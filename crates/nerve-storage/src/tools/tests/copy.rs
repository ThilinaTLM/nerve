use tempfile::tempdir;

use super::*;
use std::fs;
use std::path::Path;

use crate::home::{HomeClass, Manifest};

fn home(root: &Path) -> std::path::PathBuf {
    let home = root.join("source");
    for directory in [
        "config",
        "data/conversations/c1",
        "secrets",
        "logs",
        "backups",
    ] {
        fs::create_dir_all(home.join(directory)).unwrap();
    }
    let manifest = Manifest::current(HomeClass::Disposable, Vec::new());
    fs::write(
        home.join("manifest.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    fs::write(home.join("config/daemon.json"), "{}").unwrap();
    fs::write(home.join("logs/daemon.log"), "x").unwrap();
    home
}

#[test]
fn copies_the_active_layout_and_leaves_the_rest() {
    let root = tempdir().unwrap();
    let source = home(root.path());
    let destination = root.path().join("new/copy");
    copy_home(&source, &destination).unwrap();
    assert!(destination.join("manifest.json").is_file());
    assert!(destination.join("config/daemon.json").is_file());
    assert!(!destination.join("logs").exists());
    assert!(!destination.join("backups").exists());
    // Both locks are released.
    HomeLock::try_acquire(&source).unwrap();
    HomeLock::try_acquire(&destination).unwrap();
}

#[test]
fn refuses_an_existing_or_overlapping_destination() {
    let root = tempdir().unwrap();
    let source = home(root.path());
    let inside = copy_home(&source, &source.join("copy")).unwrap_err();
    assert!(
        inside.to_string().contains("contain one another"),
        "{inside}"
    );
    let existing = root.path().join("existing");
    fs::create_dir(&existing).unwrap();
    let taken = copy_home(&source, &existing).unwrap_err();
    assert!(taken.to_string().contains("already exists"), "{taken}");
}

#[cfg(unix)]
#[test]
fn a_link_removes_the_partial_copy() {
    let root = tempdir().unwrap();
    let source = home(root.path());
    std::os::unix::fs::symlink("/etc/hostname", source.join("data/link")).unwrap();
    let destination = root.path().join("copy");
    let error = copy_home(&source, &destination).unwrap_err();
    assert!(error.to_string().contains("linked or special"), "{error}");
    assert!(!destination.exists());
}
