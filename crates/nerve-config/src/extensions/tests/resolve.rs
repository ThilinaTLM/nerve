use serde_json::json;

use super::*;

fn definition() -> Definition {
    let schema = json!({"fields": {
        "site": {"type": "string", "label": "Site", "format": "url"},
        "mode": {"type": "enum", "label": "Mode", "default": "a",
                 "options": [{"value": "a", "label": "A"}, {"value": "b", "label": "B"}]},
        "extra": {"type": "number", "label": "Extra", "scopes": ["user"],
                  "visibleWhen": {"field": "mode", "equals": "b"}, "min": 1.0}
    }});
    Definition {
        id: "jira".into(),
        settings_version: 1,
        enabled_by_default: false,
        settings: serde_json::from_value(schema).unwrap(),
        migrations: BTreeMap::new(),
    }
}

fn entries(value: Value) -> IndexMap<String, ExtensionEntry> {
    serde_json::from_value(value).unwrap()
}

fn layer(layer: LayerName, entries: &IndexMap<String, ExtensionEntry>) -> Layer<'_> {
    Layer {
        layer,
        profile: None,
        locked: false,
        entries,
    }
}

#[test]
fn layers_validate_and_hide() {
    let user = entries(json!({
        "jira": {"version": 1, "enabled": true, "settings": {"site": " https://x.test/a ", "extra": 2}},
        "gone": {"version": 1}
    }));
    let project = entries(json!({"jira": {"version": 1, "settings": {"extra": 3, "bad": 1}}}));
    let result = resolve_extensions(
        &[definition()],
        &[
            layer(LayerName::User, &user),
            layer(LayerName::Project, &project),
        ],
    );
    let jira = &result.extensions["jira"];
    assert!(jira.enabled);
    assert_eq!(jira.value("site"), Some(&json!("https://x.test/a/")));
    // Hidden: kept but not visible.
    assert_eq!(jira.fields["extra"].value, Some(json!(2)));
    assert_eq!(jira.value("extra"), None);
    let codes: Vec<_> = result.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        ["unknown-extension", "unknown-field", "scope-not-allowed"]
    );
    assert_eq!(result.unknown.len(), 1);
}

#[test]
fn a_newer_entry_is_skipped_whole() {
    let user = entries(json!({"jira": {"version": 2, "enabled": true}}));
    let result = resolve_extensions(&[definition()], &[layer(LayerName::User, &user)]);
    assert!(!result.extensions["jira"].enabled);
    assert_eq!(
        result.diagnostics[0].message,
        "Settings were saved by a newer version (2 > 1); they are read-only and ignored."
    );
}
