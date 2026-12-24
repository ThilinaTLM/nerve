use tempfile::tempdir;

use super::*;
use crate::home::{HomeClass, Manifest};
use std::fs;
use std::path::Path;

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

/// An old home with one project document and one project on disk.
fn old_home(root: &Path) -> PathBuf {
    let source = home(root);
    let project = root.join("work/app");
    fs::create_dir_all(project.join(".nerve")).unwrap();
    fs::write(project.join(".nerve/settings.json"), "{}").unwrap();
    fs::write(project.join("code.rs"), "").unwrap();
    let db = Connection::open(source.join("data/nerve.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE domain_documents (namespace TEXT, data BLOB)")
        .unwrap();
    let document = format!(r#"{{"id":"p","dir":"{}","n":1}}"#, project.display());
    db.execute(
        "INSERT INTO domain_documents VALUES ('project', ?1)",
        [document.into_bytes()],
    )
    .unwrap();
    source
}

fn options(root: &Path, corrupt: Option<Corruption>) -> RehearseOptions {
    RehearseOptions {
        source: root.join("source"),
        data: root.join("data"),
        slot: 7,
        corrupt,
        force_reset: false,
    }
}

#[test]
fn redirects_projects_damages_and_records_checksums() {
    let root = tempdir().unwrap();
    old_home(root.path());
    let prepared = rehearse(
        &options(root.path(), Some(Corruption::RuntimeShape)),
        |_| Ok(()),
    )
    .unwrap();
    let redirected = prepared.projects.join("app");
    assert!(redirected.join(".nerve/settings.json").is_file());
    assert!(!redirected.join("code.rs").exists());
    let db = Connection::open(prepared.home.join("data/nerve.sqlite")).unwrap();
    let data: Vec<u8> = db
        .query_row("SELECT data FROM domain_documents", [], |row| row.get(0))
        .unwrap();
    assert_eq!(
        String::from_utf8(data).unwrap(),
        format!(r#"{{"id":"p","dir":"{}","n":1}}"#, redirected.display())
    );
    let damaged = prepared.corrupted.unwrap();
    assert_eq!(damaged, prepared.home.join("config/daemon.json"));
    assert_eq!(fs::read(&damaged).unwrap(), b"[]");
    let checksums = fs::read_to_string(&prepared.checksums).unwrap();
    // sha256("[]")
    assert!(checksums.contains(&format!(
        "4f53cda18c2baa0c0354bb5f9a3ecbe5ed12ab4d8e11ba873c2f11161202b945  {}",
        damaged.display()
    )));
}

#[test]
fn an_existing_slot_and_slot_one_are_refused() {
    let root = tempdir().unwrap();
    old_home(root.path());
    fs::create_dir_all(root.path().join("data/storage-7")).unwrap();
    let existing = rehearse(&options(root.path(), None), |_| Ok(())).unwrap_err();
    assert!(
        existing.to_string().starts_with("Slot exists"),
        "{existing}"
    );
    let first = RehearseOptions {
        slot: 1,
        ..options(root.path(), None)
    };
    assert!(rehearse(&first, |_| Ok(())).is_err());
}

#[test]
fn a_failed_sign_in_removal_deletes_the_copy() {
    let root = tempdir().unwrap();
    old_home(root.path());
    let failed = rehearse(&options(root.path(), None), |_| {
        Err(StorageError::Refused("no".into()))
    });
    assert!(failed.is_err());
    assert!(!root.path().join("data/storage-7").exists());
}
