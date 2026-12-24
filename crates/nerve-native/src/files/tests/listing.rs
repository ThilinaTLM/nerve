use super::*;
use crate::core::test_support::tempdir;

#[test]
fn lists_sorted_with_ignored_flags_and_confines_to_root() {
    let root = tempdir("listing");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".gitignore"), "node_modules/\n*.log\n").unwrap();
    for file in ["file10.txt", "file2.txt", "B.txt", "a.txt", "x.log"] {
        fs::write(root.join(file), "").unwrap();
    }
    let entries = list_directory(&root, "", true).unwrap();
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        [
            ".git",
            "node_modules",
            "src",
            ".gitignore",
            "a.txt",
            "B.txt",
            "file2.txt",
            "file10.txt",
            "x.log"
        ]
    );
    let ignored: Vec<_> = entries
        .iter()
        .filter(|e| e.ignored)
        .map(|e| &e.name[..])
        .collect();
    assert_eq!(ignored, [".git", "node_modules", "x.log"]);
    assert!(
        !list_directory(&root, "", false)
            .unwrap()
            .iter()
            .any(|e| e.name.starts_with('.'))
    );
    assert!(list_directory(&root, "../", true).is_err());
    let inner = list_directory(&root, "node_modules", true).unwrap();
    assert!(inner.is_empty());
    fs::write(root.join("node_modules/dep.js"), "").unwrap();
    assert!(list_directory(&root, "node_modules", true).unwrap()[0].ignored);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("src", root.join("link")).unwrap();
        std::os::unix::fs::symlink("/etc", root.join("outside")).unwrap();
        let entries = list_directory(&root, "", true).unwrap();
        let link = entries.iter().find(|e| e.name == "link").unwrap();
        assert!(link.symlink && link.kind == EntryKind::Directory);
        let outside = entries.iter().find(|e| e.name == "outside").unwrap();
        assert!(outside.symlink && outside.kind == EntryKind::Other);
    }
    let _ = fs::remove_dir_all(&root);
}
