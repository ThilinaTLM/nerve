use super::*;
use crate::test_support::tempdir;
use std::fs;

fn run(root: &Path, query: &str, tweak: impl FnOnce(&mut ContentOptions)) -> EntrySearchOutput {
    let mut options = ContentOptions {
        query: query.into(),
        ..ContentOptions::default()
    };
    tweak(&mut options);
    search_entries(root, &options, &AtomicBool::new(false)).unwrap()
}

fn paths(found: &EntrySearchOutput) -> Vec<&str> {
    found.entries.iter().map(|e| e.path.as_str()).collect()
}

#[test]
fn finds_binary_files_and_folders_by_name() {
    let root = tempdir("entries");
    for folder in ["assets/logos", "dist", "src/zip", ".git"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    fs::write(root.join(".gitignore"), "dist/\n").unwrap();
    fs::write(root.join("assets/logos/😀 Logo.png"), b"\x89PNG\0").unwrap();
    // Larger than what the content search reads.
    let large = fs::File::create(root.join("assets/app.zip")).unwrap();
    large.set_len(11 * 1024 * 1024).unwrap();
    fs::write(root.join("src/zip/mod.rs"), "").unwrap();
    fs::write(root.join("src/unzip.rs"), "").unwrap();
    fs::write(root.join("dist/app.apk"), b"\0").unwrap();
    fs::write(root.join(".git/zip"), "").unwrap();

    // Only names count, so files below a matching folder are left out.
    let zip = run(&root, "zip", |_| {});
    assert_eq!(paths(&zip), ["src/zip", "assets/app.zip", "src/unzip.rs"]);
    assert_eq!(zip.entries[0].kind, PathKind::Directory);
    assert_eq!(zip.entries[1].ranges, [(11, 14)]);
    // A slash searches the path.
    assert_eq!(paths(&run(&root, "src/zip/", |_| {})), ["src/zip/mod.rs"]);
    // Offsets are UTF-16: the emoji counts twice.
    let logo = run(&root, "logo.", |_| {});
    assert_eq!(logo.entries[0].ranges, [(16, 21)]);

    assert_eq!(paths(&run(&root, "*.zip", |_| {})), ["assets/app.zip"]);
    assert_eq!(
        paths(&run(&root, "assets/*.zip", |_| {})),
        ["assets/app.zip"]
    );
    assert!(run(&root, "assets/*.png", |_| {}).entries.is_empty());
    let deep = run(&root, "assets/**/*.png", |_| {});
    assert_eq!(paths(&deep), ["assets/logos/😀 Logo.png"]);

    assert!(run(&root, "apk", |_| {}).entries.is_empty());
    let ignored = run(&root, "apk", |o| o.include_ignored = true);
    assert_eq!(paths(&ignored), ["dist/app.apk"]);

    let options = run(&root, r"\.(zip|png)$", |o| {
        o.regex = true;
        o.exclude = vec!["logos".into()];
    });
    assert_eq!(paths(&options), ["assets/app.zip"]);
    let rust = run(&root, "zip", |o| o.include = vec!["*.rs".into()]);
    assert_eq!(paths(&rust), ["src/unzip.rs"]);
    assert!(
        run(&root, "ZIP", |o| o.case_sensitive = true)
            .entries
            .is_empty()
    );
    let limited = run(&root, "zip", |o| o.max_results = Some(1));
    assert_eq!(
        (paths(&limited), limited.truncated),
        (vec!["src/zip"], true)
    );
    let _ = fs::remove_dir_all(&root);
}
