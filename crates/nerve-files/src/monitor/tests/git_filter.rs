use std::path::Path;
use std::process::Command;

use super::*;
use crate::test_support::tempdir;

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(root)
        .args(["-c", "protocol.file.allow=always"])
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .expect("git");
    assert!(
        status.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&status.stderr)
    );
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn filter(root: &Path) -> GitFilter {
    GitFilter::new(
        root.to_path_buf(),
        GitReadPort {
            directory: |root| Ok(root.join(".git")),
            fingerprint: |_| Ok(0),
        },
    )
}

#[test]
fn drops_only_what_git_ignores_and_does_not_track() {
    let root = tempdir("git-filter");
    git(&root, &["init", "-q"]);
    write(&root, ".gitignore", "target/\n*.log\n");
    write(&root, ".ignore", "notes/\n");
    let mut filter = filter(&root);
    write(&root, "target/debug/app", "x");
    // No index yet: nothing is tracked.
    assert!(!filter.relevant(&root.join("target/debug/app")));

    write(&root, "target/kept.txt", "x");
    git(&root, &["add", "-f", "target/kept.txt"]);
    for (path, relevant) in [
        ("", true),
        ("src/main.rs", true),
        // `.ignore` is not a Git rule.
        ("notes/todo.md", true),
        (".git", true),
        (".git/index", true),
        (".git/worktrees/other/HEAD", true),
        ("target", true),
        ("target/kept.txt", true),
        ("target/.gitignore", true),
        ("target/debug", false),
        ("target/debug/app", false),
        ("target/debug/nested/.git/HEAD", false),
        ("build.log", false),
    ] {
        assert_eq!(filter.relevant(&root.join(path)), relevant, "{path}");
    }

    write(&root, ".gitignore", "*.log\n");
    assert!(filter.relevant(&root.join(".gitignore")));
    assert!(filter.relevant(&root.join("target/debug/app")));
}

#[test]
fn a_submodule_follows_its_own_rules() {
    let base = tempdir("git-filter-submodule");
    let (library, root) = (base.join("library"), base.join("app"));
    std::fs::create_dir_all(&library).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    git(&library, &["init", "-q"]);
    write(&library, ".gitignore", "out/\n");
    write(&library, "build/tracked.rs", "x");
    git(&library, &["add", "."]);
    git(&library, &["commit", "-qm", "library"]);
    git(&root, &["init", "-q"]);
    write(&root, ".gitignore", "build/\n");
    git(&root, &["submodule", "add", "-q", "../library", "library"]);

    let mut filter = GitFilter::new(
        root.clone(),
        GitReadPort {
            directory: |root| {
                Ok(if root.ends_with("library") {
                    root.join("../.git/modules/library")
                } else {
                    root.join(".git")
                })
            },
            fingerprint: |_| Ok(0),
        },
    );
    assert!(filter.relevant(&root.join("library/build/tracked.rs")));
    assert!(!filter.relevant(&root.join("library/out/object")));
}
