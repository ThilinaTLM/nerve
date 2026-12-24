use super::*;
use crate::ports::PortFuture;

fn snapshot() -> Snapshot {
    Snapshot::parse(&json!({
        "revision": 1,
        "providers": [{ "id": "openai" }],
        "models": [
            { "id": "faux-fast", "name": "Faux", "api": "faux", "provider": "nerve-faux",
              "reasoning": false, "supportedThinkingLevels": ["off"] },
            { "id": "bench", "name": "Bench", "api": "faux", "provider": "bench", "faux": true },
            { "id": "first", "name": "First", "api": "openai-responses", "provider": "openai",
              "baseUrl": "https://api.openai.test", "reasoning": true,
              "thinkingLevelMap": { "off": null }, "cost": { "input": 1 },
              "contextWindow": 100, "headers": { "a": "template", "b": "template" } },
            { "id": "second", "name": "", "api": "openai-completions", "provider": "openai",
              "baseUrl": "https://two.test" },
        ],
    }))
}

fn entry(provider: &str, model_id: &str) -> Value {
    json!({
        "provider": provider, "modelId": model_id, "name": "Mine", "reasoning": true,
        "supportedThinkingLevels": ["off", "high", "max"], "input": ["text"],
        "cost": { "input": 0 }, "contextWindow": 0, "maxTokens": 0,
    })
}

#[test]
fn clamps_to_the_next_higher_then_lower_level() {
    let model = json!({ "reasoning": true, "thinkingLevelMap": { "low": null, "high": null } });
    assert_eq!(
        supported_thinking_levels(&model),
        ["off", "minimal", "medium"]
    );
    assert_eq!(clamp_thinking_level(&model, "low"), "medium");
    assert_eq!(clamp_thinking_level(&model, "max"), "medium");
    assert_eq!(clamp_thinking_level(&model, "nonsense"), "off");
    assert_eq!(clamp_thinking_level(&json!({}), "high"), "off");
}

#[test]
fn a_manual_model_inherits_connection_settings_but_not_saved_defaults() {
    let mut manual = entry("openai", "new-model");
    manual["headers"] = json!({ "b": "mine" });
    let model = snapshot().custom_model(&manual).unwrap();
    assert_eq!(
        serde_json::to_string(&model).unwrap(),
        concat!(
            r#"{"id":"new-model","name":"Mine","api":"openai-responses","provider":"openai","#,
            r#""baseUrl":"https://api.openai.test","reasoning":true,"#,
            r#""thinkingLevelMap":{"off":"off","minimal":null,"low":null,"medium":null,"#,
            r#""xhigh":null,"max":"max"},"#,
            r#""input":["text"],"cost":{"input":0},"contextWindow":0,"maxTokens":0,"#,
            r#""headers":{"a":"template","b":"mine"}}"#
        )
    );
    assert_eq!(supported_thinking_levels(&model), ["off", "high", "max"]);
    assert_eq!(snapshot().custom_model(&entry("local", "x")), None);
}

#[test]
fn resolves_custom_then_dev_bench_then_builtin_else_faux() {
    let snapshot = snapshot();
    let id = |provider, model, custom: &[Value]| {
        snapshot.resolve(provider, model, custom).unwrap()["name"].clone()
    };
    assert_eq!(id("openai", "first", &[entry("openai", "first")]), "Mine");
    assert_eq!(id("openai", "first", &[]), "First");
    assert_eq!(id("bench", "bench", &[]), "Bench");
    assert_eq!(id("openai", "gone", &[]), "Faux");
    assert_eq!(id("local", "x", &[entry("local", "x")]), "Faux");
}

#[test]
fn lists_duplicates_at_the_first_position_with_the_last_value() {
    let listed = snapshot().list(&[entry("openai", "first"), entry("local", "x")]);
    let names: Vec<_> = listed.iter().map(|model| model.name.as_str()).collect();
    assert_eq!(names, ["Faux", "Bench", "Mine", "second"]);
    assert!(listed[1].faux && !listed[0].faux);
    assert_eq!(listed[3].input, ["text"]);
}

struct Secrets;

impl HeaderSecrets for Secrets {
    fn get<'a>(&'a self, name: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async move { Ok((name == "known").then(|| "secret".to_owned())) })
    }
}

#[tokio::test]
async fn headers_and_connection_settings_come_from_the_provider() {
    let mut model = entry("local", "x");
    model["headers"] = json!({ "b": { "credential": "gone" }, "c": { "value": "3" } });
    let config = json!({
        "providers": [{ "id": "local", "api": "openai-completions", "baseUrl": "http://l",
            "compat": { "z": 1 },
            "headers": { "a": { "credential": "known" }, "d": { "value": "4" } } }],
        "models": [model.clone()],
    });
    let lenient = custom_entry(&config, &model, Some(&Secrets), false)
        .await
        .unwrap();
    assert_eq!(
        lenient["headers"],
        json!({ "a": "secret", "d": "4", "c": "3" })
    );
    assert_eq!(
        (&lenient["api"], &lenient["compat"]["z"]),
        (&json!("openai-completions"), &json!(1))
    );
    assert_eq!(
        literal_entries(&config)[0]["headers"],
        json!({ "d": "4", "c": "3" })
    );
    let error = custom_entry(&config, &model, Some(&Secrets), true)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Model header credential unavailable");
}

#[test]
fn publishing_and_credential_changes_raise_the_generation() {
    let catalog = Catalog::default();
    catalog.publish(snapshot());
    catalog.bump();
    assert_eq!(catalog.generation(), 2);
    assert!(catalog.snapshot().is_builtin_provider("openai"));
}
