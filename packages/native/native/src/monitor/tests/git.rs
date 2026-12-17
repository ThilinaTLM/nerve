use super::*;

#[test]
fn watch_plan_uses_injected_directory_and_preserves_errors() {
    let reads = GitReadPort {
        directory: |_| Err("synthetic read error".into()),
        fingerprint: |_| Ok(42),
    };
    assert_eq!(
        watch_paths(Path::new("synthetic"), 16, reads),
        Err("synthetic read error".into())
    );
}

#[test]
fn watch_plan_bounds_paths_and_omits_objects_with_injected_reads() {
    let root = std::env::temp_dir().join(format!(
        "nerve-monitor-port-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join(".git/refs/heads")).unwrap();
    fs::create_dir_all(root.join(".git/objects")).unwrap();
    let reads = GitReadPort {
        directory: |repository| Ok(repository.join(".git")),
        fingerprint: |_| Ok(42),
    };
    let paths = watch_paths(&root, 16, reads).unwrap();
    assert_eq!(
        paths,
        vec![
            root.clone(),
            root.join(".git"),
            root.join(".git/refs"),
            root.join(".git/refs/heads")
        ]
    );
    assert_eq!(watch_paths(&root, 2, reads).unwrap(), paths[..2]);
    fs::remove_dir_all(root).unwrap();
}
