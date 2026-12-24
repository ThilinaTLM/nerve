use super::*;

fn stored() -> Value {
    json!({ "version": 1,
        "providers": [{ "id": "p", "displayName": "P", "api": "openai-completions",
            "baseUrl": "http://p", "headers": {
                "X-Key": { "credential": "secret:p" },
                "X-Team": { "credential": "secret:team" },
                "X-Plain": { "value": "1" } } }],
        "models": [{ "provider": "p", "modelId": "m" }],
        "authentication": { "kept": true } })
}

#[test]
fn an_edit_keeps_hidden_references_and_a_literal_replaces_one() {
    let seen = catalog_of(&stored());
    assert_eq!(seen["providers"][0]["headers"], json!({ "X-Plain": "1" }));
    assert!(seen.get("authentication").is_none());
    let mut provider = seen["providers"][0].clone();
    provider["headers"] = json!({ "x-team": "2" });
    let next = apply(&stored(), Edit::UpsertProvider(provider));
    assert_eq!(
        next["providers"][0]["headers"],
        json!({ "X-Key": { "credential": "secret:p" }, "x-team": { "value": "2" } })
    );
    assert_eq!(next["authentication"], json!({ "kept": true }));
    assert!(next["models"][0].get("headers").is_none());
}

#[test]
fn deleting_a_provider_deletes_its_models() {
    let next = apply(&stored(), Edit::DeleteProvider("p".into()));
    assert_eq!(
        next,
        json!({ "version": 1, "providers": [], "models": [], "authentication": { "kept": true } })
    );
}
