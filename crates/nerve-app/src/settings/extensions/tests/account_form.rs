use serde_json::json;

use super::*;

fn kind() -> AccountKind {
    serde_json::from_value(json!({
        "kind": "acme", "label": "Acme account",
        "fields": {
            "name": { "type": "string", "label": "Name" },
            "siteUrl": { "type": "string", "label": "Site URL", "format": "url" },
            "region": { "type": "enum", "label": "Region", "default": "eu",
                        "options": [{ "value": "eu", "label": "Europe" }] },
            "port": { "type": "number", "label": "Port", "min": 1 },
            "tls": { "type": "boolean", "label": "TLS", "default": true },
        },
        "secrets": { "token": { "label": "API token" }, "key": { "label": "Key" } },
    }))
    .expect("a kind")
}

fn filled(site: &str) -> Vec<(String, Field, Input)> {
    let mut inputs = initial_fields(&kind(), None);
    inputs[0].2 = Input::Text(site.to_string());
    inputs
}

fn secrets(token: &str, key: &str) -> Vec<(String, String)> {
    vec![("token".into(), token.into()), ("key".into(), key.into())]
}

#[test]
fn a_new_account_starts_from_the_kinds_defaults_and_never_a_secret() {
    let inputs = initial_fields(&kind(), None);
    let keys: Vec<&str> = inputs.iter().map(|(k, ..)| k.as_str()).collect();
    assert_eq!(keys, ["siteUrl", "region", "port", "tls"]);
    assert_eq!(inputs[1].2, Input::Text("eu".into()));
    assert_eq!(inputs[3].2, Input::Switch(true));
}

#[test]
fn fields_are_normalized_and_secrets_required_only_while_none_is_stored() {
    let inputs = filled("acme.example.test/");
    let sent = submit(&kind(), " Work ", &inputs, &secrets("t", "k"), false).expect("valid");
    assert_eq!(sent.name, "Work");
    assert_eq!(
        serde_json::Value::Object(sent.fields),
        json!({ "siteUrl": "https://acme.example.test", "region": "eu", "tls": true })
    );
    assert_eq!(sent.secrets.len(), 2);

    let missing = submit(&kind(), "Work", &inputs, &secrets("t", " "), false);
    assert_eq!(missing, Err("Enter the Key.".to_string()));
    // Editing keeps what is stored: only what was typed is sent.
    let edit = submit(&kind(), "Work", &inputs, &secrets("", "k"), true).expect("valid");
    assert_eq!(edit.secrets.keys().collect::<Vec<_>>(), ["key"]);
}

#[test]
fn what_the_daemon_would_reject_is_refused() {
    let name = |name: &str| submit(&kind(), name, &filled(""), &secrets("t", "k"), false);
    assert_eq!(name("  "), Err("Enter an account name.".to_string()));
    for url in [
        "ftp://x",
        "https://u:p@x.test",
        "https://x.test?q=1",
        "https://x.test/#a",
    ] {
        let result = submit(&kind(), "a", &filled(url), &secrets("t", "k"), false);
        assert!(result.is_err(), "{url}");
    }
    let mut inputs = filled("");
    inputs[2].2 = Input::Text("0".into());
    let low = submit(&kind(), "a", &inputs, &secrets("t", "k"), false);
    assert_eq!(low, Err("Port: At least 1.".to_string()));
}

#[test]
fn only_a_ready_account_of_a_testable_kind_is_tested() {
    let testable = AccountKind {
        test: true,
        ..kind()
    };
    let account = |state: &str| Account {
        state: state.to_string(),
        ..Account::default()
    };
    assert!(can_test(&testable, &account("ready")));
    assert!(!can_test(&testable, &account("failed")));
    assert!(!can_test(&kind(), &account("ready")));
}

#[test]
fn help_links_stop_before_trailing_punctuation() {
    assert_eq!(
        help_parts("Create one at https://example.test/tokens."),
        [
            ("Create one at ".to_string(), false),
            ("https://example.test/tokens".to_string(), true),
            (".".to_string(), false),
        ]
    );
}
