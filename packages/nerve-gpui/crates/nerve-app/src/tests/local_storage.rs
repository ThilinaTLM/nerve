use super::file::write_atomic;
use super::*;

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
