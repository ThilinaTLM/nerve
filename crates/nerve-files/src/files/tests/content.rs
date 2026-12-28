use super::*;
use crate::test_support::tempdir;
use std::fs;

fn run(root: &Path, query: &str, tweak: impl FnOnce(&mut ContentOptions)) -> ContentSearchOutput {
    let mut options = ContentOptions {
        query: query.into(),
        ..ContentOptions::default()
    };
    tweak(&mut options);
    search_content(root, options, Arc::new(AtomicBool::new(false))).unwrap()
}

#[test]
fn honors_ignore_rules_globs_binary_files_and_utf16_ranges() {
    let root = tempdir("content");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("dist")).unwrap();
    fs::write(root.join(".gitignore"), "dist/\n").unwrap();
    fs::write(
        root.join("src/a.ts"),
        "one\n😀 Needle here\nneedle needle\n",
    )
    .unwrap();
    fs::write(root.join("src/b.md"), "needle in docs\n").unwrap();
    fs::write(root.join("dist/out.js"), "needle\n").unwrap();
    fs::write(root.join("bin.dat"), b"needle\0binary").unwrap();

    let all = run(&root, "needle", |_| {});
    let paths: Vec<_> = all.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["src/a.ts", "src/b.md"]);
    let a = &all.files[0].matches;
    assert_eq!(a[0].line, 2);
    assert_eq!(a[0].ranges, [(3, 9)]); // emoji is two UTF-16 units
    assert_eq!(a[1].ranges, [(0, 6), (7, 13)]);

    let ignored = run(&root, "needle", |o| o.include_ignored = true);
    assert!(ignored.files.iter().any(|f| f.path == "dist/out.js"));
    assert!(!ignored.files.iter().any(|f| f.path == "bin.dat"));

    let ts = run(&root, "needle", |o| o.include = vec!["*.ts".into()]);
    assert_eq!(ts.files.len(), 1);
    let no_docs = run(&root, "needle", |o| o.exclude = vec!["*.md".into()]);
    assert_eq!(no_docs.files.len(), 1);

    assert!(
        run(&root, "NEEDLE", |o| o.case_sensitive = true)
            .files
            .is_empty()
    );
    assert_eq!(run(&root, r"ne+dle\b", |o| o.regex = true).files.len(), 2);
    assert!(run(&root, "need", |o| o.whole_word = true).files.is_empty());
    let limited = run(&root, "needle", |o| o.max_results = Some(1));
    assert!(limited.truncated);
    assert!(
        search_content(
            &root,
            ContentOptions {
                query: "(".into(),
                regex: true,
                ..Default::default()
            },
            Arc::new(AtomicBool::new(false))
        )
        .is_err()
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn invalid_patterns_are_condensed_with_a_column() {
    let err = |query: &str| {
        search_content(
            Path::new("."),
            ContentOptions {
                query: query.into(),
                regex: true,
                ..Default::default()
            },
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap_err()
    };
    assert_eq!(err("(").as_str(), "INVALID_SEARCH_PATTERN::Unclosed group");
    assert_eq!(
        err("ab[").as_str(),
        "INVALID_SEARCH_PATTERN:3:Unclosed character class"
    );
    assert_eq!(
        err("*a").as_str(),
        "INVALID_SEARCH_PATTERN:1:Repetition operator missing expression"
    );
}

#[test]
fn long_lines_are_windowed_around_the_first_match() {
    let root = tempdir("windowed");
    fs::write(
        root.join("min.js"),
        format!("{}target{}\n", "x".repeat(1000), "y".repeat(1000)),
    )
    .unwrap();
    let out = run(&root, "target", |o| o.max_preview_chars = Some(50));
    let m = &out.files[0].matches[0];
    assert_eq!(m.text.chars().count(), 50);
    let (start, end) = m.ranges[0];
    let units: Vec<u16> = m.text.encode_utf16().collect();
    assert_eq!(
        String::from_utf16(&units[start as usize..end as usize]).unwrap(),
        "target"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn line_ends_match_before_crlf() {
    let root = tempdir("content-crlf");
    fs::write(root.join("a.txt"), "one end\r\ntwo end\n").unwrap();
    let output = run(&root, "end$", |options| options.regex = true);
    let found: Vec<_> = output.files[0]
        .matches
        .iter()
        .map(|line| (line.text.as_str(), line.ranges.clone()))
        .collect();
    assert_eq!(
        found,
        [("one end", vec![(4, 7)]), ("two end", vec![(4, 7)])]
    );
}
