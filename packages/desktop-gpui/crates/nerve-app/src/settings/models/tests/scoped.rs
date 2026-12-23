use nerve_client::contracts::ModelInfo;
use serde_json::json;

use super::*;

fn model(provider: &str, id: &str, name: &str) -> ModelInfo {
    serde_json::from_value(json!({
        "provider": provider, "modelId": id, "name": name, "label": name,
        "reasoning": false, "supportedThinkingLevels": ["off"], "input": ["text"],
        "contextWindow": 1000, "maxOutputTokens": 100,
    }))
    .unwrap()
}

#[test]
fn models_are_grouped_in_catalog_order_with_gone_ones_last() {
    let available = [
        model("openai", "gpt-6", "GPT-6"),
        model("anthropic", "opus", "Claude Opus"),
        model("anthropic", "haiku", "Claude Haiku"),
        model("anthropic", "sonnet", "Claude Sonnet"),
    ];
    let available: Vec<&ModelInfo> = available.iter().collect();
    let scoped = [
        ("openai", "gpt-6"),
        ("anthropic", "opus"),
        ("google", "old"),
        ("anthropic", "haiku"),
    ]
    .map(|(provider, id)| ModelRef {
        provider: provider.into(),
        model_id: id.into(),
    });
    let groups: Vec<(String, Vec<String>)> = scoped_groups(&scoped, &available)
        .into_iter()
        .map(|g| {
            let ids = g
                .rows
                .iter()
                .map(|r| r.selection.model_id.clone())
                .collect();
            (g.label, ids)
        })
        .collect();
    let expected = [
        ("Anthropic", vec!["haiku", "opus"]),
        ("OpenAI", vec!["gpt-6"]),
        ("No longer available", vec!["old"]),
    ]
    .map(|(label, ids)| {
        let ids = ids.into_iter().map(str::to_string).collect::<Vec<_>>();
        (label.to_string(), ids)
    });
    assert_eq!(groups, expected);
}
