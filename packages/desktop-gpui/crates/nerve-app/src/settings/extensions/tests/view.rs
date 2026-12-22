use serde_json::{Value, json};

use super::*;
use crate::settings::extensions::model::ExtensionsView;

/// The web test's `atlassian` fixture.
fn value() -> Value {
    let field = |value: Value, visible: bool| json!({ "value": value, "source": { "layer": "user" }, "visible": visible });
    json!({
        "metadata": {
            "id": "atlassian", "name": "Atlassian",
            "description": "Jira and Confluence through one Atlassian account.",
            "source": "builtin", "enabledByDefault": false,
            "contributes": {
                "namespaces": [
                    { "id": "atlassian", "helper": true, "summary": "site" },
                    { "id": "jira", "label": "Jira", "enabledBy": "jira",
                      "requiresAccount": "account", "summary": "Issues" },
                    { "id": "confluence", "enabledBy": "confluence",
                      "requiresAccount": "account", "summary": "Pages" },
                ],
                "tools": [], "skills": [],
            },
        },
        "settingsSchema": {
            "sections": [{ "id": "extra", "title": "Extra" }],
            "fields": {
                "account": { "type": "account", "kind": "atlassian", "label": "Account" },
                "jira": { "type": "boolean", "label": "Jira", "default": false },
                "confluence": { "type": "boolean", "label": "Confluence", "default": false },
                "project": { "type": "string", "label": "Project", "section": "extra",
                             "advanced": true, "scopes": ["user"] },
                "hidden": { "type": "string", "label": "Hidden",
                            "visibleWhen": { "field": "jira", "equals": true } },
            },
        },
        "accountKinds": [{ "kind": "atlassian", "label": "Atlassian account",
                           "fields": {}, "secret": { "label": "API token" } }],
        "enabled": { "value": true, "source": { "layer": "user" } },
        "fields": {
            "account": field(json!("a1"), true),
            "jira": field(json!(true), true),
            "confluence": field(json!(true), true),
            "project": field(json!("NRV"), true),
            "hidden": field(json!("x"), false),
        },
        "stored": null, "readOnly": false, "locked": [],
        "availability": {
            "jira": { "configured": true, "available": true },
            "confluence": { "configured": true, "available": true },
        },
    })
}

fn extension(patch: impl FnOnce(&mut Value)) -> Extension {
    let mut value = value();
    patch(&mut value);
    serde_json::from_value(value).expect("an extension")
}

fn accounts() -> AccountChoices {
    [(
        "atlassian".to_string(),
        vec![AccountChoice {
            id: "a1".into(),
            name: "Nerve Test".into(),
            detail: None,
            kind: "atlassian".into(),
        }],
    )]
    .into()
}

fn broken() -> Extension {
    extension(|v| {
        v["availability"] = json!({
            "jira": { "configured": true, "available": false,
                      "reason": "no Atlassian account is selected for Jira.", "fix": "x" },
            "confluence": { "configured": false, "available": true },
        })
    })
}

#[test]
fn the_summary_names_the_account_and_products_never_on_or_off() {
    assert_eq!(
        extension_summary(&extension(|_| {}), &accounts()),
        "Nerve Test · Jira, Confluence"
    );
    let empty = extension(|v| {
        for key in ["account", "jira", "confluence", "project"] {
            v["fields"][key]["value"] = Value::Null;
        }
    });
    assert_eq!(
        extension_summary(&empty, &accounts()),
        "Jira and Confluence through one Atlassian account."
    );
}

#[test]
fn a_problem_and_its_fix_follow_the_failing_namespace() {
    let broken = broken();
    assert_eq!(
        extension_problem(&broken).as_deref(),
        Some("No Atlassian account is selected for Jira.")
    );
    let fix = |accounts: &AccountChoices| extension_fix(&broken, accounts, &[]).expect("a fix");
    assert_eq!(fix(&AccountChoices::new()).label, "Add account");
    assert_eq!(fix(&accounts()).label, "Choose account");
    assert_eq!(fix(&accounts()).section, "accounts");
    assert_eq!(extension_fix(&extension(|_| {}), &accounts(), &[]), None);
    let off = extension(|v| {
        v["enabled"]["value"] = json!(false);
        v["availability"]["jira"] =
            json!({ "configured": true, "available": false, "reason": "x", "fix": "x" });
    });
    assert_eq!(extension_problem(&off), None);
}

#[test]
fn hidden_fields_are_left_out_and_unsettable_ones_are_read_only() {
    let sections = field_sections(&extension(|_| {}), Level::Project);
    let titles: Vec<&str> = sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Settings", "Extra"]);
    assert!(
        sections
            .iter()
            .all(|s| s.items().all(|i| i.key != "hidden"))
    );
    let project = &sections[1].advanced[0];
    assert_eq!(
        project.read_only.as_deref(),
        Some("Set in your user settings")
    );
    let locked = extension(|v| {
        v["fields"]["jira"]["source"] = json!({ "locked": true, "profile": "Planning" })
    });
    let jira = field_sections(&locked, Level::User)[0]
        .fields
        .iter()
        .find(|i| i.key == "jira")
        .cloned()
        .expect("jira");
    assert_eq!(lock_owner(&jira), Some("Planning"));
}

#[test]
fn a_switch_moves_onto_its_namespace_row_and_an_account_onto_its_list() {
    let layout = detail_layout(&extension(|_| {}), Level::User);
    assert_eq!(layout.accounts.len(), 1);
    assert_eq!(layout.accounts[0].1, "atlassian");
    assert!(matches!(
        layout.features[0].control,
        FeatureControl::Switch(_)
    ));
    assert_eq!(layout.features[0].title, "Jira");
    assert_eq!(layout.helpers, ["atlassian"]);
    assert_eq!(layout.sections.len(), 1, "only Extra stays in Settings");

    // Shared by two namespaces: the switch stays in Settings.
    let shared = extension(|v| {
        v["metadata"]["contributes"]["namespaces"][2]["enabledBy"] = json!(["jira", "confluence"]);
        v["settingsSchema"]["fields"]["account"]["section"] = json!("extra");
    });
    let layout = detail_layout(&shared, Level::User);
    assert!(layout.accounts.is_empty());
    assert!(matches!(
        &layout.features[0].control,
        FeatureControl::Setting { on: true, section } if section == "settings"
    ));
}

#[test]
fn changes_compare_with_the_default_or_the_users_value() {
    let stored =
        extension(|v| v["stored"] = json!({ "settings": { "jira": true, "confluence": false } }));
    let changes = extension_changes(&stored, Level::User, &accounts(), None);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes["jira"], "Off");
    let inherited = extension(|v| v["fields"]["jira"]["value"] = json!(true));
    let changes = extension_changes(&stored, Level::Project, &accounts(), Some(&inherited));
    assert_eq!(changes.keys().collect::<Vec<_>>(), ["confluence"]);
}

#[test]
fn entry_edits_keep_every_other_stored_key() {
    let stored = extension(|v| {
        v["stored"] =
            json!({ "enabled": false, "settings": { "jira": true, "future": { "a": 1 } } })
    });
    assert_eq!(
        entry_with_setting(&stored, "project", Some(json!("X"))),
        json!({ "enabled": false, "settings": { "jira": true, "future": { "a": 1 }, "project": "X" } })
    );
    assert_eq!(
        entry_with_setting(&stored, "jira", None),
        json!({ "enabled": false, "settings": { "future": { "a": 1 } } })
    );
    assert_eq!(
        entry_with_enabled(&stored, true)["settings"],
        json!({ "jira": true, "future": { "a": 1 } })
    );
    assert_eq!(parse_number(" 2 "), Ok(Some(json!(2))));
    assert_eq!(parse_number("1.5"), Ok(Some(json!(1.5))));
    assert_eq!(parse_number(""), Ok(None));
    assert_eq!(parse_number("two"), Err(()));
}

#[test]
fn platform_fields_offer_only_definitions_the_extension_may_select() {
    let kinds: Vec<AccountKind> = serde_json::from_value(json!([
        { "kind": "gh", "label": "GitHub", "platform": "github",
          "origins": ["https://api.github.com"], "fields": {} },
        { "kind": "ghe", "label": "GitHub Enterprise", "platform": "github",
          "origins": ["https://*.example.com"], "fields": {} },
    ]))
    .expect("kinds");
    let using = extension(|v| {
        v["accountKinds"] = json!([]);
        v["uses"] = json!([{ "platform": "github", "origins": ["https://api.github.com"] }]);
    });
    assert_eq!(
        eligible_kinds(&using, &kinds).keys().collect::<Vec<_>>(),
        ["gh"]
    );
    let scoped = extension(|v| {
        v["accountKinds"] = json!([]);
        v["uses"] = json!([{ "platform": "github", "scopes": ["repo"] }]);
    });
    assert!(eligible_kinds(&scoped, &kinds).is_empty());
    assert!(origin_covers(
        "https://*.example.com",
        "https://a.example.com"
    ));
    assert!(!origin_covers(
        "https://*.example.com",
        "https://a.b.example.com"
    ));
    assert!(!origin_covers(
        "https://*.example.com",
        "http://a.example.com"
    ));
    assert!(origin_covers(
        "https://{site}.atlassian.net",
        "https://x.atlassian.net"
    ));
    assert!(!origin_covers("https://api.github.com", "*"));
}

#[test]
fn an_installed_extension_says_what_it_waits_for() {
    let view: ExtensionsView = serde_json::from_value(json!({ "catalog": [
        { "id": "a", "source": "user", "state": "pending_consent", "consent": { "update": true } },
        { "id": "b", "source": "project", "state": "invalid", "version": "1.0.0", "path": "/p",
          "diagnostics": [{ "level": "warning", "message": "w" }, { "level": "error", "message": "e" }] },
    ]}))
    .expect("a view");
    let [waiting, invalid] = view.catalog.as_slice() else {
        panic!("two entries");
    };
    assert_eq!(
        installed_problem(waiting).as_deref(),
        Some("Changed outside Nerve. Review what is new.")
    );
    assert!(consent_state(waiting).can_review);
    assert_eq!(installed_problem(invalid).as_deref(), Some("e"));
    assert_eq!(installed_summary(invalid), "v1.0.0 · /p");
    assert_eq!(state_badge("invalid"), Some(("Invalid", Some(true))));
    assert_eq!(state_badge("enabled"), None);
}
