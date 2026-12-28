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
    let document = format!(r#"{{"id":"p","dir":{},"n":1}}"#, serde_json::json!(project));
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
        slots: root.join("slots"),
        slot: 7,
        corrupt,
        force_reset: false,
    }
}

// A checksum file cannot name a path with a backslash, so this is refused on Windows.
#[cfg(unix)]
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
        format!(
            r#"{{"id":"p","dir":{},"n":1}}"#,
            serde_json::json!(redirected)
        )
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
    fs::create_dir_all(root.path().join("slots/7/home")).unwrap();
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
    assert!(!root.path().join("slots/7/home").exists());
}

#[cfg(unix)]
fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(unix)]
#[test]
fn the_baseline_holds_sha256sum_lines_and_only_complete_files_appear() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempdir().unwrap();
    let root = nerve_compat::path::realpath(root.path()).unwrap();
    let (home, projects) = (root.join("home"), root.join("projects"));
    let output = root.join("baseline.sha");
    fs::create_dir_all(home.join("data")).unwrap();
    fs::create_dir(&projects).unwrap();
    let paths = [
        home.join("data/nerve.sqlite"),
        home.join("manifest.json"),
        projects.join("config.json"),
    ];
    // Larger than one read, and empty.
    let contents = [b"0123456789abcdef".repeat(8192), Vec::new(), b"{}".to_vec()];
    for (path, bytes) in paths.iter().zip(&contents) {
        fs::write(path, bytes).unwrap();
    }
    fs::write(&output, "old baseline").unwrap();
    fs::set_permissions(&output, fs::Permissions::from_mode(0o644)).unwrap();
    write_baseline(&home, &projects, &output).unwrap();
    let expected: String = paths
        .iter()
        .zip(&contents)
        .map(|(path, bytes)| format!("{}  {}\n", sha256(bytes), path.display()))
        .collect();
    assert_eq!(fs::read_to_string(&output).unwrap(), expected);
    assert_eq!(
        fs::metadata(&output).unwrap().permissions().mode() & 0o777,
        0o600
    );

    std::os::unix::fs::symlink(&paths[0], projects.join("unsafe")).unwrap();
    let error = write_baseline(&home, &projects, &output).unwrap_err();
    assert!(error.to_string().contains("linked or special"), "{error}");
    assert_eq!(fs::read_to_string(&output).unwrap(), expected);
    let mut names: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["baseline.sha", "home", "projects"]);
}

#[test]
fn redirection_keeps_the_other_fields_and_both_spellings() {
    let mut document = serde_json::json!(
        {"id": "project", "dir": "/real/repo", "directory": "/real/repo", "other": 1}
    );
    redirect(&mut document, Path::new("/isolated")).unwrap();
    let repo = Path::new("/isolated").join("repo");
    assert_eq!(
        document,
        serde_json::json!({"id": "project", "dir": repo, "directory": repo, "other": 1})
    );
    assert!(redirect(&mut serde_json::json!({}), Path::new("/isolated")).is_err());
}

#[test]
fn checksum_names_use_forward_slashes() {
    assert_eq!(
        checksum_name(r"C:\home\data", '\\').as_deref(),
        Some("C:/home/data")
    );
    assert_eq!(checksum_name(r"/home/a\b", '/'), None);
    assert_eq!(checksum_name("/home/a\nb", '/'), None);
}
