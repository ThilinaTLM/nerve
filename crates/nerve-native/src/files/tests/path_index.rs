use super::*;
use crate::core::test_support::tempdir;
use std::time::{Duration, Instant};

fn wait_ready(index: &PathIndex) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while lock(&index.inner.state).building {
        assert!(Instant::now() < deadline, "index build timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn paths(index: &PathIndex, query: &str) -> Vec<String> {
    index
        .search(query, 50, None)
        .matches
        .into_iter()
        .map(|m| m.path)
        .collect()
}

#[test]
fn indexes_with_ignore_rules_ranks_matches_and_applies_changes() {
    let root = tempdir("index");
    fs::create_dir_all(root.join("src/deep")).unwrap();
    fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".gitignore"), "node_modules/\n").unwrap();
    fs::write(root.join("src/main.rs"), "").unwrap();
    fs::write(root.join("src/deep/module.rs"), "").unwrap();
    fs::write(root.join("node_modules/pkg/main.js"), "").unwrap();
    fs::write(root.join(".git/config"), "").unwrap();
    let index = PathIndex::new(root.clone(), None).unwrap();
    wait_ready(&index);

    let result = index.search("main", 10, None);
    assert!(!result.incomplete);
    assert_eq!(result.matches[0].path, "src/main.rs");
    assert_eq!(result.matches.len(), 1);
    assert_eq!(result.matches[0].positions, [4, 5, 6, 7]);
    assert!(paths(&index, "config").is_empty());
    assert_eq!(
        index
            .search("src", 10, Some(&[PathKind::Directory]))
            .matches
            .iter()
            .map(|m| m.path.as_str())
            .collect::<Vec<_>>(),
        ["src", "src/deep"]
    );
    assert_eq!(index.search("", 100, None).matches.len(), index.len());

    fs::write(root.join("src/new_file.ts"), "").unwrap();
    fs::remove_file(root.join("src/main.rs")).unwrap();
    index.apply_changes(vec!["src/new_file.ts".into(), "src/main.rs".into()]);
    assert_eq!(paths(&index, "new_file"), ["src/new_file.ts"]);
    assert!(paths(&index, "main").is_empty());

    fs::remove_dir_all(root.join("src/deep")).unwrap();
    index.apply_changes(vec!["src/deep".into()]);
    assert!(paths(&index, "module").is_empty());

    fs::create_dir_all(root.join("lib/x")).unwrap();
    fs::write(root.join("lib/x/a.rs"), "").unwrap();
    index.apply_changes(vec!["lib".into()]);
    assert_eq!(paths(&index, "lib/x/a"), ["lib/x/a.rs"]);

    // Editing .gitignore re-evaluates its directory.
    fs::write(root.join(".gitignore"), "node_modules/\nlib/\n").unwrap();
    index.apply_changes(vec![".gitignore".into()]);
    assert!(paths(&index, "lib/x/a").is_empty());
    index.close();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn budget_marks_index_incomplete() {
    let root = tempdir("budget");
    for i in 0..20 {
        fs::write(root.join(format!("f{i}.txt")), "").unwrap();
    }
    let index = PathIndex::new(root.clone(), Some(5)).unwrap();
    wait_ready(&index);
    let result = index.search("", 100, None);
    assert!(result.incomplete);
    assert!(result.matches.len() <= 5);
    let _ = fs::remove_dir_all(&root);
}
