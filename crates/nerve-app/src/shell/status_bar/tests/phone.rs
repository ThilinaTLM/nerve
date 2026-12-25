use super::*;

fn usage(provider: &str, percents: &[f64]) -> Usage {
    let quotas: Vec<_> = percents
        .iter()
        .map(|p| {
            serde_json::json!({
                "id": "session", "label": "Session", "usedPercent": p,
                "resetsAt": null, "resetAfterSeconds": null, "windowMinutes": null,
            })
        })
        .collect();
    serde_json::from_value(serde_json::json!({
        "provider": provider, "quotas": quotas, "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .unwrap()
}

#[test]
fn only_a_quota_past_the_red_line_is_announced() {
    assert!(usage_attention(&[usage("anthropic", &[90.])]).is_none());
    let usages = [
        usage("anthropic", &[91., 20.]),
        usage("openai-codex", &[97.]),
    ];
    assert_eq!(usage_attention(&usages).map(|(_, p)| p), Some(97.));
}
