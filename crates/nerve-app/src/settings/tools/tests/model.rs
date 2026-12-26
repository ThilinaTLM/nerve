use serde_json::json;

use super::*;

#[test]
fn a_layers_choices_sit_on_top_of_what_it_inherits() {
    let inherited = json!({ "tools": { "bash": { "settings": {
        "autoPromotion": { "enabled": true, "afterMs": 120000 }, "maxTimeoutMs": 900000,
    } } } });
    let user = json!({ "tools": { "bash": { "settings": { "shellPath": "/bin/zsh" } } } });
    let value = payload("bash", &inherited, &[&user]);
    assert_eq!(
        settings_summary("bash", &value, str::to_string).as_deref(),
        Some("/bin/zsh · background after 120 s")
    );
    assert_eq!(payload("web_fetch", &inherited, &[&user]), json!({}));
}

#[test]
fn a_cleared_field_resets_the_layers_choice() {
    let own = json!({ "tools": { "python_exec": {
        "enabled": false, "settings": { "interpreterPath": "/usr/bin/python3" },
    } } });
    let (changes, resets) = mutation(
        "python_exec",
        &json!({ "enabled": true, "settings": {} }),
        &own,
    );
    assert_eq!(changes["tools"]["python_exec"]["enabled"], true);
    assert_eq!(
        resets,
        ["/overrides/tools/python_exec/settings/interpreterPath"]
    );
}

#[test]
fn auto_backgrounding_is_written_and_reset_as_one_value() {
    let auto = json!({ "enabled": false, "afterMs": 1000 });
    let own = json!({ "tools": { "bash": { "settings": { "autoPromotion": auto } } } });
    let (_, resets) = mutation(
        "bash",
        &json!({ "settings": { "autoPromotion": auto } }),
        &own,
    );
    assert!(resets.is_empty());
}

#[test]
fn seconds_are_whole_and_bounded() {
    assert_eq!(whole_seconds(" 30 ", 3600), Some(30));
    for bad in ["", "0", "1.5", "3601", "-1"] {
        assert_eq!(whole_seconds(bad, 3600), None, "{bad}");
    }
    assert_eq!(tool_label("web_search"), "Web search");
}
