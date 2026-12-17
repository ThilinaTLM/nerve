use super::*;
use crate::core::test_support::tempdir;
use std::fs;

#[test]
fn nested_rules_negation_and_ignored_parents_follow_git_precedence() {
    let dir = tempdir("rules");
    fs::create_dir_all(dir.join("src/inner")).unwrap();
    fs::create_dir_all(dir.join("build")).unwrap();
    fs::write(dir.join(".gitignore"), "build/\n*.log\n").unwrap();
    fs::write(dir.join("src/.gitignore"), "!keep.log\n").unwrap();
    fs::write(dir.join("src/inner/.ignore"), "secret.txt\n").unwrap();
    let mut matcher = IgnoreMatcher::new(&dir);
    assert!(matcher.is_ignored(&dir.join("build"), true));
    assert!(matcher.is_ignored(&dir.join("build/out.js"), false));
    assert!(matcher.is_ignored(&dir.join("a.log"), false));
    assert!(!matcher.is_ignored(&dir.join("src/keep.log"), false));
    assert!(matcher.is_ignored(&dir.join("src/other.log"), false));
    assert!(matcher.is_ignored(&dir.join("src/inner/secret.txt"), false));
    assert!(!matcher.is_ignored(&dir.join("src/main.rs"), false));
    assert!(matcher.is_ignored(&dir.join(".git"), true));
    let _ = fs::remove_dir_all(&dir);
}
