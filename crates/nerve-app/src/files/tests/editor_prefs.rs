use super::*;

#[test]
fn older_or_partial_values_use_defaults() {
    let prefs: EditorPrefs = serde_json::from_str("{}").unwrap();
    assert_eq!(prefs, EditorPrefs::default());
    let prefs: EditorPrefs = serde_json::from_str(r#"{"wrapLines":true,"regex":true}"#).unwrap();
    assert!(prefs.wrap_lines);
    assert!(prefs.regex);
    assert!(!prefs.match_case);
    assert!(!prefs.whole_word);
}

#[test]
fn search_options_round_trip() {
    let prefs = EditorPrefs {
        wrap_lines: true,
        highlight_occurrences: true,
        match_case: true,
        whole_word: true,
        regex: true,
    };
    let options = prefs.search_options();
    assert_eq!(
        options,
        SearchOptions {
            match_case: true,
            whole_word: true,
            regex: true,
        }
    );
    let json = serde_json::to_string(&prefs).unwrap();
    assert_eq!(serde_json::from_str::<EditorPrefs>(&json).unwrap(), prefs);
}
