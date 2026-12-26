use super::file::{parse, write_atomic};

#[test]
fn unreadable_storage_starts_empty() {
    assert!(parse(b"{not json").is_empty());
    assert!(parse(b"[1, 2]").is_empty());
    assert_eq!(parse(br#"{"theme":"graphite"}"#)["theme"], "graphite");
}

#[test]
fn atomic_write_replaces_the_file_and_leaves_no_temp() {
    let dir = std::env::temp_dir().join(format!("nerve-local-storage-{}", std::process::id()));
    let path = dir.join("gpui").join("local-storage.json");
    write_atomic(&path, b"{\"a\":1}").unwrap();
    write_atomic(&path, b"{\"a\":2}").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"{\"a\":2}");
    assert!(!path.with_extension("json.tmp").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nothing_is_written_into_a_home_before_the_daemon_admitted_it() {
    let home = std::env::temp_dir().join(format!("nerve-fresh-home-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut store = super::file::Store::for_home(&home);
    assert!(!store.ready());
    std::fs::write(home.join("manifest.json"), b"{}").unwrap();
    assert!(store.ready());
    std::fs::remove_dir_all(home).unwrap();
}
