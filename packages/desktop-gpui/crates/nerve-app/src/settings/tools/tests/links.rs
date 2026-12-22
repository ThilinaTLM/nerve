use serde_json::json;

use super::*;

fn extension(id: &str, value: Value) -> Extension {
    let mut base = json!({
        "metadata": { "id": id, "name": id, "contributes": { "namespaces": [] } },
        "enabled": { "value": true },
    });
    for (key, value) in value.as_object().expect("an object") {
        base[key] = value.clone();
    }
    serde_json::from_value(base).unwrap()
}

fn web(value: Value) -> Extension {
    let mut body = json!({
        "settingsSchema": { "fields": { "account": { "type": "account", "kind": "tavily" } } },
        "accountKinds": [{ "kind": "tavily" }],
    });
    for (key, value) in value.as_object().expect("an object") {
        body[key] = value.clone();
    }
    extension("web-search", body)
}

fn accounts() -> Accounts {
    serde_json::from_value(json!({
        "accounts": [
            { "kind": "tavily", "id": "t1", "name": "Tavily work", "level": "user" },
            { "kind": "tavily", "id": "t2", "name": "Other", "level": "project", "projectId": "p" },
        ],
        "kinds": [{ "kind": "tavily" }],
    }))
    .unwrap()
}

#[test]
fn an_extension_tool_names_its_extension_and_account() {
    let owner = web(json!({ "fields": { "account": { "value": "t1" } } }));
    let state = extension_tool_state("web_search", &owner, &accounts().visible(None));
    assert_eq!(
        state.summary.as_deref(),
        Some("web-search extension · Tavily work")
    );
    assert_eq!(accounts().visible(None).accounts.len(), 1);
    assert_eq!(accounts().visible(Some("p")).accounts.len(), 2);
}

#[test]
fn a_tool_that_is_not_usable_says_how_to_fix_it() {
    let owner = web(json!({ "toolAvailability": {
        "web_search": { "configured": true, "available": false, "reason": "no account." },
    } }));
    let state = extension_tool_state("web_search", &owner, &accounts());
    assert_eq!(state.problem.as_deref(), Some("No account."));
    assert_eq!(state.fix.unwrap().label, "Choose account");
    let state = extension_tool_state("web_search", &owner, &Accounts::default());
    assert_eq!(state.fix.unwrap().section, "accounts");
    let off = web(json!({ "enabled": { "value": false } }));
    assert!(extension_tool_state("web_search", &off, &accounts()).disabled);
}

#[test]
fn quick_script_lists_namespaces_and_links_an_unusable_one() {
    let diagram = extension(
        "diagram",
        json!({ "availability": { "diagram": { "configured": true, "available": true } } }),
    );
    let none = Accounts::default();
    let state = core_tool_state("quick_script", std::slice::from_ref(&diagram), &none).unwrap();
    assert_eq!(
        state.summary.as_deref(),
        Some("files, artifacts, image, diagram")
    );
    assert_eq!(core_tool_state("web_fetch", &[diagram], &none), None);
    let broken = extension(
        "atlassian",
        json!({ "availability": {
            "jira": { "configured": true, "available": false, "reason": "no account." },
        } }),
    );
    let state = core_tool_state("quick_script", &[broken], &none).unwrap();
    assert_eq!(state.fix.unwrap().extension, "atlassian");
}

#[test]
fn a_platform_definition_must_cover_the_origins_a_use_declares() {
    assert!(origin_covers(
        "https://*.atlassian.net",
        "https://a.atlassian.net"
    ));
    assert!(origin_covers("https://{site}", "https://any.host.example"));
    assert!(!origin_covers(
        "https://*.atlassian.net",
        "https://a.b.atlassian.net"
    ));
    assert!(!origin_covers("https://api.example", "http://api.example"));
}
