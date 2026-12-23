use super::*;

#[test]
fn defaults_match_the_web_panel_plus_compact_folders() {
    let p = Preferences::default();
    assert!(!p.hide_ignored && p.show_dotfiles && p.auto_reveal && p.compact_folders);
}

#[test]
fn missing_fields_keep_their_defaults() {
    let p: Preferences = serde_json::from_str(r#"{"hideIgnored":true}"#).unwrap();
    assert!(p.hide_ignored && p.show_dotfiles && p.auto_reveal && p.compact_folders);
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Preferences>(&json).unwrap(), p);
}
