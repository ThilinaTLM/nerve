use super::*;

#[test]
fn dirty_tracks_the_saved_baseline() {
    let saved = Rope::from("fn main() {}\n");
    assert!(!is_dirty(&saved.clone(), &saved));
    assert!(is_dirty(&Rope::from("fn main() { }\n"), &saved));
    // Same length, different text.
    assert!(is_dirty(&Rope::from("fn main() {]\n"), &saved));
    // Editing back to the baseline is clean again.
    assert!(!is_dirty(&Rope::from("fn main() {}\n"), &saved));
}

#[test]
fn detects_indentation() {
    assert_eq!(
        detect_indent("fn a() {\n  b();\n    c();\n}\n"),
        Indent {
            hard_tabs: false,
            size: 2
        }
    );
    assert_eq!(
        detect_indent("fn a() {\n    b();\n}\n"),
        Indent {
            hard_tabs: false,
            size: 4
        }
    );
    assert!(detect_indent("a {\n\tb;\n}\n").hard_tabs);
}

#[test]
fn finds_words_and_occurrences() {
    let text = "let foo = foo_bar + foo;";
    assert_eq!(word_at(text, 5), Some(4..7));
    assert_eq!(word_at(text, 7), Some(4..7));
    assert_eq!(word_at(text, 3), Some(0..3));
    assert_eq!(occurrences(text, "foo"), vec![4..7, 10..13, 20..23]);
    assert!(occurrences(text, "").is_empty());
}

mod find {
    use super::super::search::{SearchOptions, compile, find_all, replace_all, replacement_for};

    const PLAIN: SearchOptions = SearchOptions {
        match_case: false,
        whole_word: false,
        regex: false,
    };

    #[test]
    fn plain_search_is_literal_and_case_insensitive_by_default() {
        let re = compile("a.b", PLAIN).unwrap();
        assert_eq!(find_all("a.b AxB A.B", &re), vec![0..3, 8..11]);
        let cased = SearchOptions {
            match_case: true,
            ..PLAIN
        };
        assert_eq!(
            find_all("a.b A.B", &compile("a.b", cased).unwrap()),
            vec![0..3]
        );
    }

    #[test]
    fn whole_word_skips_matches_inside_words() {
        let options = SearchOptions {
            whole_word: true,
            ..PLAIN
        };
        let re = compile("foo", options).unwrap();
        assert_eq!(find_all("foo foobar _foo foo.", &re), vec![0..3, 16..19]);
    }

    #[test]
    fn regex_search_matches_lines_and_expands_groups() {
        let options = SearchOptions {
            regex: true,
            ..PLAIN
        };
        let re = compile(r"^let (\w+)", options).unwrap();
        let text = "let a = 1;\nlet b = 2;\n  let c";
        let found = find_all(text, &re);
        assert_eq!(found, vec![0..5, 11..16]);
        assert_eq!(
            replacement_for(&re, text, &found[1], "var $1", options),
            "var b"
        );
        assert_eq!(
            replace_all(text, &re, "var $1", options),
            "var a = 1;\nvar b = 2;\n  let c"
        );
        // Plain mode keeps `$1` literal.
        let plain = compile("let", PLAIN).unwrap();
        assert_eq!(replace_all("let x", &plain, "$1", PLAIN), "$1 x");
    }

    #[test]
    fn invalid_regex_reports_an_error_and_empty_matches_are_skipped() {
        let options = SearchOptions {
            regex: true,
            ..PLAIN
        };
        let error = compile("(", options).unwrap_err();
        assert!(!error.contains('\n') && !error.is_empty(), "{error}");
        let re = compile("x*", options).unwrap();
        assert_eq!(find_all("axxb", &re), vec![1..3]);
    }
}

mod comments {
    use super::super::comment::{comment_syntax, toggle};

    fn rust() -> super::super::comment::CommentSyntax {
        comment_syntax("rust").unwrap()
    }

    #[test]
    fn comments_at_the_smallest_indent_and_uncomments_again() {
        let code = "    fn a() {\n        b();\n\n    }\n";
        let commented = toggle(code, rust());
        assert_eq!(commented, "    // fn a() {\n    //     b();\n\n    // }\n");
        assert_eq!(toggle(&commented, rust()), code);
    }

    #[test]
    fn a_mixed_block_gets_commented() {
        assert_eq!(toggle("// a\nb\n", rust()), "// // a\n// b\n");
    }

    #[test]
    fn block_comment_languages_wrap_each_line() {
        let css = comment_syntax("css").unwrap();
        assert_eq!(toggle("a { }\n", css), "/* a { } */\n");
        assert_eq!(toggle("/* a { } */\n", css), "a { }\n");
        assert!(comment_syntax("json").is_none());
    }
}

mod bracket_pairs {
    use super::super::brackets::matching_pair;

    #[test]
    fn pairs_nest_and_prefer_the_bracket_before_the_cursor() {
        let text = "f(a[1], (b))";
        assert_eq!(matching_pair(text, 2), Some((1, 11)));
        assert_eq!(matching_pair(text, 12), Some((11, 1)));
        assert_eq!(matching_pair(text, 9), Some((8, 10)));
        assert_eq!(matching_pair("(]", 1), None);
        assert_eq!(matching_pair("x", 1), None);
    }
}
