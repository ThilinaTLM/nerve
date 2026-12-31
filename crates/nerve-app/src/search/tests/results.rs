use super::*;

/// The preview, and the parts of it that are highlighted.
fn shown(text: &str, start: usize, end: usize) -> (String, Vec<String>) {
    let (text, ranges) = preview(text, [(start, end)]);
    let marked = ranges.into_iter().map(|r| text[r].to_string()).collect();
    (text, marked)
}

#[test]
fn a_preview_drops_the_indentation() {
    let (text, marked) = shown("    foo bar", 8, 11);
    assert_eq!((text.as_str(), marked), ("foo bar", vec!["bar".into()]));
    // A match in the indentation leaves nothing to highlight.
    assert_eq!(shown("    foo", 0, 2), ("foo".into(), vec![]));
}

#[test]
fn a_preview_cuts_a_long_lead_in() {
    let line = format!("{}needle tail", "é".repeat(60));
    let (text, marked) = shown(&line, 60, 66);
    assert_eq!(text, format!("…{}needle tail", "é".repeat(12)));
    assert_eq!(marked, ["needle"]);
    // Twelve characters fit as they are.
    let line = format!("{}needle", "x".repeat(12));
    assert_eq!(shown(&line, 12, 18).0, line);
}

#[test]
fn a_response_is_counted_and_found_by_path() {
    let response = serde_json::json!({
        "files": [
            {"path": "a.ts", "matches": [
                {"line": 3, "text": "hit", "ranges": [[0, 3]]},
                {"line": 9, "text": "\tthe hit", "ranges": [[5, 8]]},
            ]},
            {"path": "b.ts", "matches": [{"line": 1, "text": "hit", "ranges": [[0, 3]]}]},
        ],
        "truncated": true,
        "searchedFiles": 7,
    });
    let results = Results::from(
        serde_json::from_value::<FilesystemProjectContentSearchResult>(response).expect("valid"),
    );
    assert_eq!((results.hits, results.truncated), (3, true));
    let hit = &results.file("a.ts").expect("listed").hits[1];
    assert_eq!((hit.line, &*hit.text), (9, "the hit"));
    assert_eq!(&hit.text[hit.ranges[0].clone()], "hit");
    assert!(results.file("c.ts").is_none());
}

#[test]
fn a_name_match_is_split_between_the_name_and_its_folder() {
    let response = serde_json::json!({
        "entries": [
            {"path": "é/zip/app.zip", "kind": "file", "ranges": [[2, 5], [10, 13]]},
            {"path": "zip", "kind": "directory", "ranges": [[0, 3]]},
        ],
        "truncated": false,
        "searchedEntries": 9,
    });
    let results = NameResults::from(
        serde_json::from_value::<FilesystemProjectEntriesSearchResult>(response).expect("valid"),
    );
    let file = results.entry("é/zip/app.zip").expect("listed");
    let marked = |text: &str, ranges: &[Range<usize>]| -> Vec<String> {
        ranges.iter().map(|r| text[r.clone()].to_string()).collect()
    };
    assert_eq!(marked("é/zip/", &file.in_folder), ["zip"]);
    assert_eq!(marked("app.zip", &file.in_name), ["zip"]);
    let folder = results.entry("zip").expect("listed");
    assert!(folder.directory && folder.in_folder.is_empty());
    assert_eq!(marked("zip", &folder.in_name), ["zip"]);
}

#[test]
fn globs_are_separated_by_commas_and_lines() {
    assert_eq!(parse_globs("  "), Vec::<String>::new());
    assert_eq!(
        parse_globs("src/**, !*.test.ts\n*.rs"),
        ["src/**", "!*.test.ts", "*.rs"]
    );
}
