use nerve_ui::components::SyntaxRole;

use super::*;

fn roles(code: &str, lang: &str) -> Vec<(String, SyntaxRole)> {
    highlight(code, lang)
        .unwrap_or_else(|| panic!("no highlight for {lang}"))
        .iter()
        .map(|(range, role)| (code[range.clone()].to_string(), *role))
        .collect()
}

#[test]
fn every_supported_language_highlights() {
    let samples = [
        ("bash", "if [ -f x ]; then echo \"hi\"; fi"),
        ("css", "a { color: red; margin: 0 }"),
        ("diff", "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n"),
        ("html", "<div class=\"a\">hi</div>"),
        ("javascript", "const x = () => 42;"),
        ("jsx", "const x = <div id=\"a\">hi</div>;"),
        ("json", "{\"a\": [1, true, null]}"),
        ("markdown", "# Title\n\nsome *text* and `code`\n"),
        ("python", "def f(x):\n    return x + 1\n"),
        ("rust", "fn main() { let x = 1; }"),
        ("typescript", "let x: number = 1;"),
        ("tsx", "const x: number = <b>1</b> as any;"),
        ("xml", "<a b=\"c\">d</a>"),
        ("yaml", "a: 1\nb: [x, y]\n"),
    ];
    for (lang, code) in samples {
        assert!(!roles(code, lang).is_empty(), "{lang}");
    }
}

#[test]
fn spans_are_ordered_and_on_char_boundaries() {
    let code = "fn main() { let s = \"héllo wörld\"; // ünï\n}";
    let spans = highlight(code, "rust").unwrap();
    let mut at = 0;
    for (range, _) in spans.iter() {
        assert!(range.start >= at && range.end > range.start);
        assert!(code.is_char_boundary(range.start) && code.is_char_boundary(range.end));
        at = range.end;
    }
}

#[test]
fn maps_captures_to_roles() {
    let found = roles("fn main() { let s = \"x\"; 42 } // hi", "rust");
    let role = |text: &str| found.iter().find(|(t, _)| t == text).map(|(_, r)| *r);
    assert_eq!(role("fn"), Some(SyntaxRole::Keyword));
    assert_eq!(role("main"), Some(SyntaxRole::Function));
    assert_eq!(role("42"), Some(SyntaxRole::Number));
    assert_eq!(role("// hi"), Some(SyntaxRole::Comment));
    assert!(found.iter().any(|(_, r)| *r == SyntaxRole::String));
}

#[test]
fn diff_uses_the_status_roles() {
    let found = roles("-old\n+new\n", "diff");
    assert_eq!(found[0].1, SyntaxRole::Removed);
    assert_eq!(found[1].1, SyntaxRole::Added);
}

#[test]
fn language_names_and_aliases_resolve() {
    assert!(highlight("x", "nope").is_none());
    assert!(highlight("echo hi", "SH").is_some());
    assert!(highlight("let a = 1;", "ts").is_some());
}

#[test]
fn language_for_path_by_extension_and_name() {
    for (path, lang) in [
        ("src/main.rs", Some("rust")),
        ("a/b/App.TSX", Some("tsx")),
        ("x.mjs", Some("javascript")),
        ("deploy.sh", Some("bash")),
        ("C:\\repo\\ci.yml", Some("yaml")),
        (".bashrc", Some("bash")),
        ("README", None),
        ("archive.tar.gz", None),
    ] {
        assert_eq!(language_for_path(path), lang, "{path}");
    }
}

#[test]
fn the_budget_is_8000_code_units_or_160_lines() {
    assert!(within_budget(&"x".repeat(MAX_CODE_UNITS)));
    assert!(!within_budget(&"x".repeat(MAX_CODE_UNITS + 1)));
    // Multi-byte text counts UTF-16 units, not bytes.
    assert!(within_budget(&"é".repeat(MAX_CODE_UNITS)));
    assert!(within_budget(&"x\n".repeat(MAX_LINES - 1)));
    assert!(!within_budget(&"x\n".repeat(MAX_LINES)));
    assert!(highlight(&"let a = 1;\n".repeat(MAX_LINES), "rust").is_none());
}

#[test]
fn results_are_cached_by_language_and_content() {
    let a = highlight("let cached = 1;", "rust").unwrap();
    let b = highlight("let cached = 1;", "rust").unwrap();
    assert!(std::sync::Arc::ptr_eq(&a, &b));
}

#[test]
fn json_keys_are_properties() {
    let found = roles("{ \"name\": \"nerve\" }", "json");
    let role = |text: &str| found.iter().find(|(t, _)| t == text).map(|(_, r)| *r);
    assert_eq!(role("\"name\""), Some(SyntaxRole::Property), "{found:?}");
    assert_eq!(role("\"nerve\""), Some(SyntaxRole::String), "{found:?}");
}

#[test]
fn markdown_highlights_inline_spans() {
    let found = roles("# T\n\nSome **bold** and *it* text.\n", "markdown");
    let role = |text: &str| found.iter().find(|(t, _)| t == text).map(|(_, r)| *r);
    assert_eq!(role("bold"), Some(SyntaxRole::Strong));
    assert_eq!(role("it"), Some(SyntaxRole::Emphasis));
}
