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

#[test]
fn every_option_row_switches_what_it_shows() {
    let checked = |p: Preferences| -> Vec<(String, bool)> {
        let rows = p.sections().into_iter().flat_map(|s| s.items);
        rows.map(|r| (r.id.to_string(), r.checked)).collect()
    };
    let before = checked(Preferences::default());
    assert_eq!(before.len(), 4);
    for (id, _) in &before {
        let after = checked(Preferences::default().toggled(id));
        for ((row, was), (_, is)) in before.iter().zip(&after) {
            assert_eq!(was != is, row == id, "{id} changed {row}");
        }
    }
}
