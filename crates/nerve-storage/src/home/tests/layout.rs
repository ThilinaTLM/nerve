use std::fs;

use super::*;

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn put(home: &Path, name: &str, text: &str) {
    let path = home.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn boot_entries_and_temp_files_leave_a_home_fresh() {
    let parent = folder();
    let home = parent.path().join("home");
    assert!(is_fresh_home(&home).unwrap());
    assert_eq!(inspect_home(&home).unwrap(), HomeInspection::Missing);
    for name in [
        "daemon.json",
        "logs/startup.jsonl",
        "crashes/a.json",
        ".daemon.json.1.2.3.0a1b2c3d.tmp",
        ".manifest.json.1.2.3.0a1b2c3d.tmp",
        "secrets/daemon-token",
        "secrets/devices.json",
        "secrets/.daemon-token.1.2.3.0a1b2c3d.tmp",
        "secrets/.devices.json.1.2.3.0a1b2c3d.tmp",
        ".DS_Store",
        "desktop.ini",
        "Thumbs.db",
        "secrets/.DS_Store",
    ] {
        put(&home, name, "x");
    }
    assert_eq!(inspect_home(&home).unwrap(), HomeInspection::Empty);

    for foreign in [
        "gpui/local-storage.json",
        ".other.1.2.3.0a1b2c3d.tmp",
        ".daemon.json.1.2.0a1b2c3d.tmp",
        "secrets/master.key",
        "gpui/.DS_Store",
    ] {
        let parent = folder();
        put(parent.path(), foreign, "x");
        assert!(!is_fresh_home(parent.path()).unwrap(), "{foreign}");
    }
}

#[test]
fn a_foreign_home_is_refused_with_the_released_messages() {
    let home = folder();
    put(home.path(), "notes.txt", "x");
    let HomeInspection::Unsupported { kind, reason } = inspect_home(home.path()).unwrap() else {
        panic!("accepted");
    };
    let error = crate::StorageError::HomeUnsupported { kind, reason };
    assert_eq!(
        error.to_string(),
        "[NERVE_HOME_ADMISSION:layout_unrecognized] NERVE_HOME is non-empty and has no nerve-home manifest.json. This version does not import older storage layouts; preserve the directory and use an empty NERVE_HOME."
    );
}

#[test]
fn only_the_released_manifest_shapes_are_accepted() {
    let home = folder();
    let inspect = |text: &str| {
        put(home.path(), "manifest.json", text);
        inspect_home(home.path()).unwrap()
    };
    let checksum = "a".repeat(64);
    let entry = format!(
        r#"{{"id":"0001","checksum":"{checksum}","appliedAt":"2026-01-02T03:04:05.000Z"}}"#
    );
    for accepted in [
        r#"{"format":"nerve-home","version":1}"#.to_owned(),
        format!(
            r#"{{"format":"nerve-home","version":2,"homeClass":"disposable","migrations":[{entry}]}}"#
        ),
    ] {
        assert!(
            matches!(inspect(&accepted), HomeInspection::Current(_)),
            "{accepted}"
        );
    }
    for rejected in [
        r#"{"format":"nerve-home","version":2}"#,
        r#"{"format":"nerve-home","version":3,"homeClass":"standard"}"#,
        r#"{"format":"nerve-home","version":1,"extra":true}"#,
        r#"{"format":"nerve-home","version":1,"homeClass":null}"#,
        r#"{"format":"nerve-home","version":1,"migrations":[{"id":"a","checksum":"b","appliedAt":"now"}]}"#,
        "not json",
    ] {
        assert!(
            matches!(
                inspect(rejected),
                HomeInspection::Unsupported {
                    kind: AdmissionKind::ManifestInvalid,
                    ..
                }
            ),
            "{rejected}"
        );
    }
}

#[test]
fn a_manifest_that_cannot_be_read_is_invalid_and_untouched() {
    let home = folder();
    put(home.path(), "manifest.json", "{broken");
    let invalid = |home: &std::path::Path| match inspect_home(home).unwrap() {
        HomeInspection::Unsupported { kind, reason } => {
            assert_eq!(kind, AdmissionKind::ManifestInvalid);
            reason
        }
        other => panic!("{other:?}"),
    };
    invalid(home.path());
    assert_eq!(
        std::fs::read_to_string(home.path().join("manifest.json")).unwrap(),
        "{broken"
    );
    std::fs::remove_file(home.path().join("manifest.json")).unwrap();
    std::fs::create_dir(home.path().join("manifest.json")).unwrap();
    invalid(home.path());
    std::fs::remove_dir(home.path().join("manifest.json")).unwrap();
    put(
        home.path(),
        "manifest.json",
        r#"{"format":"nerve-home","version":3,"homeClass":"standard"}"#,
    );
    assert!(invalid(home.path()).contains("1 or 2"));
}
