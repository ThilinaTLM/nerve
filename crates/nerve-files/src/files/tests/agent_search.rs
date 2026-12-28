use super::*;
use crate::test_support::tempdir;
use std::fs;

fn run_grep(root: &Path, roots: &[PathBuf], tweak: impl FnOnce(&mut GrepOptions)) -> GrepOutput {
    let mut options = GrepOptions {
        pattern: "needle".into(),
        limit: 100,
        ..GrepOptions::default()
    };
    tweak(&mut options);
    grep(root, roots, options, Arc::new(AtomicBool::new(false))).unwrap()
}

fn summary(output: &GrepOutput) -> Vec<String> {
    output
        .lines
        .iter()
        .map(|l| format!("{}{}{}", l.path, if l.is_match { ":" } else { "-" }, l.line))
        .collect()
}

#[test]
fn grep_is_ordered_capped_exactly_and_counts_everything() {
    let root = tempdir("agent-grep");
    for name in ["c.txt", "a.txt", "b.txt"] {
        fs::write(root.join(name), "needle\nother\nneedle\n").unwrap();
    }
    let out = run_grep(&root, std::slice::from_ref(&root), |o| o.limit = 3);
    assert_eq!(summary(&out), ["a.txt:1", "a.txt:3", "b.txt:1"]);
    assert_eq!((out.total_matches, out.total_files), (6, 3));
    let none = run_grep(&root, std::slice::from_ref(&root), |o| o.limit = 0);
    assert!(none.lines.is_empty());
    assert_eq!(none.total_matches, 6);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn grep_context_trails_the_final_match_only() {
    let root = tempdir("agent-grep-context");
    fs::write(root.join("a.txt"), "1\nneedle\n3\nneedle\n5\n6\n7\n").unwrap();
    fs::write(root.join("b.txt"), "needle\n").unwrap();
    let out = run_grep(&root, std::slice::from_ref(&root), |o| {
        o.context = 2;
        o.limit = 1;
    });
    // Quota spent on a.txt:2; line 4 is a match but is shown as trailing context.
    assert_eq!(summary(&out), ["a.txt-1", "a.txt:2", "a.txt-3", "a.txt-4"]);
    assert_eq!(out.total_matches, 3);
    assert_eq!(out.total_files, 2);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn grep_scope_hidden_ignore_binary_glob_and_single_files() {
    let root = tempdir("agent-grep-scope");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("dist")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".gitignore"), "dist/\n").unwrap();
    fs::write(root.join(".hidden.ts"), "needle\n").unwrap();
    fs::write(root.join("src/a.ts"), "NEEDLE\nneedle\n").unwrap();
    fs::write(root.join("src/b.md"), "needle\n").unwrap();
    fs::write(root.join("dist/o.js"), "needle\n").unwrap();
    fs::write(root.join(".git/x"), "needle\n").unwrap();
    fs::write(root.join("bin.dat"), b"needle\0x").unwrap();
    let all = run_grep(&root, std::slice::from_ref(&root), |_| {});
    assert_eq!(summary(&all), [".hidden.ts:1", "src/a.ts:2", "src/b.md:1"]);
    let ci = run_grep(&root, std::slice::from_ref(&root), |o| o.ignore_case = true);
    assert_eq!(ci.total_matches, 4);
    let ts = run_grep(&root, std::slice::from_ref(&root), |o| {
        o.glob = Some("*.ts".into())
    });
    assert_eq!(summary(&ts), [".hidden.ts:1", "src/a.ts:2"]);
    let files = [root.join("src/b.md"), root.join("src/a.ts")];
    let multi = run_grep(&root, &files, |_| {});
    assert_eq!(summary(&multi), ["src/a.ts:2", "src/b.md:1"]);
    // An explicitly named file is searched even when it is ignored.
    let ignored = run_grep(&root, &[root.join("dist/o.js")], |_| {});
    assert_eq!(summary(&ignored), ["dist/o.js:1"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn grep_cuts_long_lines_at_a_character_boundary_and_reports_bad_patterns() {
    let root = tempdir("agent-grep-long");
    fs::write(root.join("a.txt"), format!("needle{}\n", "é".repeat(100))).unwrap();
    let out = run_grep(&root, std::slice::from_ref(&root), |o| {
        o.max_line_bytes = Some(11)
    });
    assert_eq!(out.lines[0].text, "needleéé");
    let err = grep(
        &root,
        std::slice::from_ref(&root),
        GrepOptions {
            pattern: "(".into(),
            limit: 1,
            ..GrepOptions::default()
        },
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap_err();
    assert!(err.starts_with("INVALID_SEARCH_PATTERN"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn find_matches_names_and_full_paths_in_path_order_with_exact_totals() {
    let root = tempdir("agent-find");
    for file in [
        "a.ts",
        ".hidden/e.ts",
        "src/b.ts",
        "src/b.md",
        "src/deep/c.ts",
        "ignored/z.ts",
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }
    fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
    let find = |pattern: &str, limit: usize| {
        find_files(
            &root,
            FindOptions {
                pattern: pattern.into(),
                limit,
                timeout: None,
            },
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap()
    };
    let all = find("*.ts", 100);
    assert_eq!(
        all.paths,
        [".hidden/e.ts", "a.ts", "src/b.ts", "src/deep/c.ts"]
    );
    let capped = find("*.ts", 2);
    assert_eq!(capped.paths, [".hidden/e.ts", "a.ts"]);
    assert_eq!(capped.total, 4);
    assert_eq!(find("src/*.ts", 100).paths, ["src/b.ts"]);
    assert_eq!(
        find("src/**/*.ts", 100).paths,
        ["src/b.ts", "src/deep/c.ts"]
    );
    assert_eq!(find("deep/*.ts", 100).paths, ["src/deep/c.ts"]);
    assert_eq!(find("b.?s", 100).paths, ["src/b.ts"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn line_ends_match_before_crlf() {
    let root = tempdir("grep-crlf");
    fs::write(root.join("a.txt"), "one end\r\ntwo end\nend of three\r\n").unwrap();
    let output = run_grep(&root, std::slice::from_ref(&root), |options| {
        options.pattern = "end$".into();
        options.context = 1;
    });
    assert_eq!(output.total_matches, 2);
    assert!(output.lines.iter().all(|line| !line.text.contains('\r')));
}
