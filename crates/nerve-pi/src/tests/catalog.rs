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

/// The cases of `harness/test/models/resolution.test.ts`. The complete catalog listing is
/// compared as a whole in `catalog_differential.rs`.
fn declared(provider: &str, model_id: &str, reasoning: bool, levels: &[&str]) -> Value {
    json!({
        "provider": provider, "modelId": model_id, "name": model_id,
        "api": "openai-completions", "baseUrl": "http://localhost.invalid/v1",
        "reasoning": reasoning, "supportedThinkingLevels": levels,
    })
}

#[test]
fn advanced_model_configuration_is_preserved() {
    let mut tiered = declared("test-pi-json", "tiered", false, &["off"]);
    tiered["cost"] = json!({ "input": 1, "output": 2, "cacheRead": 0.1, "cacheWrite": 0.2,
        "tiers": [{ "inputTokensAbove": 272_000, "input": 2, "output": 3, "cacheRead": 0.2,
            "cacheWrite": 0.4 }] });
    tiered["samplingParams"] = json!({ "temperature": 0.4, "top_k": 20 });
    let model = snapshot()
        .resolve("test-pi-json", "tiered", &[tiered])
        .unwrap();
    assert_eq!(
        model["samplingParams"],
        json!({ "temperature": 0.4, "top_k": 20 })
    );
    assert_eq!(model["cost"]["tiers"][0]["inputTokensAbove"], 272_000);
}

#[test]
fn declared_reasoning_levels_constrain_the_model_the_list_and_every_clamp() {
    let definition = declared("declared-levels", "low", true, &["off", "low"]);
    let custom = [definition];
    let snapshot = snapshot();
    let model = snapshot.resolve("declared-levels", "low", &custom).unwrap();
    assert_eq!(supported_thinking_levels(&model), ["off", "low"]);
    let listed = snapshot.list(&custom);
    let entry = listed
        .iter()
        .find(|entry| entry.provider == "declared-levels");
    assert_eq!(entry.unwrap().supported_thinking_levels, ["off", "low"]);
    for level in ["medium", "high", "xhigh", "max"] {
        assert_eq!(clamp_thinking_level(&model, level), "low");
    }
    assert_eq!(clamp_thinking_level(&model, "off"), "off");
}

#[test]
fn a_custom_declaration_shadows_a_builtin_model_without_changing_it() {
    let snapshot = snapshot();
    let original = snapshot.resolve("openai", "first", &[]).unwrap();
    let custom = [declared("openai", "first", true, &["off", "low"])];
    let listed: Vec<_> = snapshot
        .list(&custom)
        .into_iter()
        .filter(|entry| entry.provider == "openai" && entry.model_id == "first")
        .collect();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].supported_thinking_levels, ["off", "low"]);
    let shadowed = snapshot.resolve("openai", "first", &custom).unwrap();
    assert_eq!(clamp_thinking_level(&shadowed, "high"), "low");
    assert_eq!(snapshot.resolve("openai", "first", &[]).unwrap(), original);
}

#[test]
fn a_model_without_reasoning_advertises_no_declared_level() {
    let custom = [declared(
        "declared-non-reasoning",
        "off",
        false,
        &["off", "high"],
    )];
    let snapshot = snapshot();
    let model = snapshot
        .resolve("declared-non-reasoning", "off", &custom)
        .unwrap();
    assert_eq!(supported_thinking_levels(&model), ["off"]);
    assert_eq!(clamp_thinking_level(&model, "high"), "off");
}

#[test]
fn publishing_and_credential_changes_raise_the_generation() {
    let catalog = Catalog::default();
    catalog.publish(snapshot());
    catalog.bump();
    assert_eq!(catalog.generation(), 2);
    assert!(catalog.snapshot().is_builtin_provider("openai"));
}
