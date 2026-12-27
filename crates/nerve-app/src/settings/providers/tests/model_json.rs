use serde_json::{Value, json};

use super::*;

const OX: &str = r#"{"id":"ox-alpha-free","name":"Ox Alpha Free (Unlimited)","reasoning":true,
"input":["text","image"],"thinkingLevelMap":{"off":null,"minimal":null,"low":"low",
"medium":null,"high":"high","xhigh":null,"max":"max"},"contextWindow":1000000,
"maxTokens":131072,"cost":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0},
"compat":{"supportsStore":false,"supportsDeveloperRole":false,"maxTokensField":"max_tokens"}}"#;

#[test]
fn a_pi_model_object_becomes_a_definition_and_round_trips() {
    let model = parse_model_json(OX, "opencode-go", None).unwrap();
    assert_eq!(model["provider"], "opencode-go");
    assert_eq!(model["modelId"], "ox-alpha-free");
    assert_eq!(
        model["supportedThinkingLevels"],
        json!(["low", "high", "max"])
    );
    assert_eq!(model["compat"]["maxTokensField"], "max_tokens");
    let again = parse_model_json(&model_to_json(&model), "opencode-go", Some(&model)).unwrap();
    assert_eq!(again, model);
}

#[test]
fn pi_defaults_and_the_id_as_name_fill_a_minimal_object() {
    let model = parse_model_json(r#"{"id":"minimal"}"#, "ollama", None).unwrap();
    assert_eq!(model["name"], "minimal");
    assert_eq!(model["contextWindow"], 128_000);
    assert_eq!(model["maxTokens"], 16_384);
    assert_eq!(model["input"], json!(["text"]));
    assert!(parse_model_json(DEFAULT_MODEL_JSON, "ollama", None).is_ok());
}

#[test]
fn an_edit_keeps_what_the_json_never_shows() {
    let stored = json!({
        "provider": "local", "modelId": "m", "name": "M",
        "baseUrl": "http://127.0.0.1:1/v1", "later": { "kept": true },
        "headers": { "X-A": "1" },
    });
    let text = model_to_json(&stored);
    assert!(!text.contains("baseUrl"));
    let saved = parse_model_json(r#"{"id":"m","name":"New"}"#, "local", Some(&stored)).unwrap();
    assert_eq!(saved["name"], "New");
    assert_eq!(saved["baseUrl"], "http://127.0.0.1:1/v1");
    assert_eq!(saved["later"], json!({ "kept": true }));
    // What the JSON does show is removed by removing it there.
    assert_eq!(saved.get("headers"), None);
}

#[test]
fn problems_read_as_the_web_shows_them() {
    let error = |text: &str| parse_model_json(text, "p", None).unwrap_err();
    assert!(parse_model_json("{", "ollama", None).is_err());
    assert!(error(r#"{"providers":{"ollama":{}}}"#).contains("one model object"));
    // The messages zod gives for the same input.
    for (text, message) in [
        ("[]", "Invalid input: expected object, received array"),
        (
            "{}",
            "id: Invalid input: expected string, received undefined",
        ),
        (
            r#"{"id":""}"#,
            "id: Too small: expected string to have >=1 characters",
        ),
        (r#"{"id":"m","apiKey":"s"}"#, "Unrecognized key: \"apiKey\""),
        (
            r#"{"id":"m","a":1,"b":2}"#,
            "Unrecognized keys: \"a\", \"b\"",
        ),
        (
            r#"{"id":"m","input":[]}"#,
            "input: Too small: expected array to have >=1 items",
        ),
        (
            r#"{"id":"m","input":["audio"]}"#,
            "input.0: Invalid option: expected one of \"text\"|\"image\"",
        ),
        (
            r#"{"id":"m","contextWindow":1.5}"#,
            "contextWindow: Invalid input: expected int, received number",
        ),
        (
            r#"{"id":"m","cost":{"tiers":[{}]}}"#,
            "cost.tiers.0.inputTokensAbove: Invalid input: expected number, received undefined",
        ),
        (
            r#"{"id":"m","thinkingLevelMap":{"huge":"x"}}"#,
            "thinkingLevelMap: Unrecognized key: \"huge\"",
        ),
        (
            r#"{"id":"m","compat":null}"#,
            "compat: Invalid input: expected record, received null",
        ),
    ] {
        assert_eq!(error(text), message, "{text}");
    }
    let dropped = parse_model_json(r#"{"id":"m","cost":{"input":1,"zzz":2}}"#, "p", None).unwrap();
    assert_eq!(dropped["cost"].get("zzz"), None);
    let mapped = r#"{"id":"m","reasoning":true,"thinkingLevelMap":{"xhigh":"x","off":null}}"#;
    assert_eq!(
        parse_model_json(mapped, "p", None).unwrap()["supportedThinkingLevels"],
        json!(["minimal", "low", "medium", "high", "xhigh"])
    );
}

#[test]
fn the_id_and_the_provider_are_required() {
    let stored: Value = json!({ "modelId": "original" });
    let error = parse_model_json(r#"{"id":"different"}"#, "ollama", Some(&stored)).unwrap_err();
    assert!(error.contains("cannot be changed"));
    assert_eq!(
        parse_model_json("{}", "", None).unwrap_err(),
        "Select a provider."
    );
}
