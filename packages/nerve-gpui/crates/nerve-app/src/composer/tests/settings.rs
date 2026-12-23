use super::*;

#[test]
fn auto_compaction_threshold_follows_the_profile_and_token_limit() {
    let settings = |compaction: Value| json!({ "compaction": compaction });
    assert_eq!(
        auto_compaction_threshold(
            &settings(json!({
                "auto": true,
                "profile": "balanced",
                "customTriggerPercent": 80,
                "triggerTokenLimit": 400_000
            })),
            1_000_000
        ),
        Some(400_000)
    );
    assert_eq!(
        auto_compaction_threshold(
            &settings(json!({
                "auto": true,
                "profile": "aggressive",
                "customTriggerPercent": 80,
                "triggerTokenLimit": null
            })),
            200_000
        ),
        Some(140_000)
    );
    assert_eq!(
        auto_compaction_threshold(
            &settings(json!({
                "auto": true,
                "profile": "custom",
                "customTriggerPercent": 75,
                "triggerTokenLimit": null
            })),
            1_000_000
        ),
        Some(750_000)
    );
    assert_eq!(
        auto_compaction_threshold(
            &settings(json!({
                "auto": false,
                "profile": "balanced",
                "customTriggerPercent": 80,
                "triggerTokenLimit": null
            })),
            1_000_000
        ),
        None
    );
    assert_eq!(
        auto_compaction_threshold(
            &settings(json!({
                "auto": true,
                "profile": "balanced",
                "customTriggerPercent": 80,
                "triggerTokenLimit": null
            })),
            0
        ),
        None
    );
    assert_eq!(auto_compaction_threshold(&json!({}), 100_000), None);
}

#[test]
fn reads_resolved_settings_and_locks() {
    let r = Resolution::from_json(&json!({
        "settings": {
            "model": {"provider": "anthropic", "modelId": "opus"},
            "reasoningLevel": "medium",
            "skills": {"file": {"review": true}, "defaults": {"nerve": true}},
            "subagents": {"scout": {"enabled": false}},
            "tools": {"subagents": {"enabled": true}}
        },
        "provenance": {
            "/reasoningLevel": {"source": "requirement", "profile": "planning"},
            "/model": {"source": "recommendation", "profile": "coding"}
        },
        "diagnostics": [{"code": "reasoning-adjusted", "pointer": "/reasoningLevel"}]
    }));
    assert_eq!(r.model().unwrap().model_id, "opus");
    assert_eq!(r.reasoning(), ThinkingLevel::Medium);
    assert_eq!(r.permission(), "autonomous");
    assert!(r.skill_enabled("file", "review"));
    assert!(r.skill_enabled("nerve", "anything"));
    assert!(!r.skill_enabled("file", "other"));
    assert!(!r.subagent_enabled("scout", true));
    assert!(r.subagent_enabled("helper", true));
    assert_eq!(r.delegation(), Some(true));
    assert_eq!(r.locked_by("/reasoningLevel").as_deref(), Some("planning"));
    assert_eq!(r.locked_by("/model"), None);
    assert!(r.has_diagnostic("reasoning-adjusted"));
}

#[test]
fn edits_sparse_documents_by_pointer() {
    let mut doc = json!({});
    set_pointer(&mut doc, "/skills/file/a~1b", json!(true));
    set_pointer(&mut doc, "/model", json!({"provider": "p", "modelId": "m"}));
    assert_eq!(doc["skills"]["file"]["a/b"], json!(true));
    let mut paths = override_paths(&doc);
    paths.sort();
    assert_eq!(paths, ["/overrides/model", "/overrides/skills/file/a~1b"]);
    remove_pointer(&mut doc, "/skills/file/a~1b");
    assert_eq!(doc, json!({"model": {"provider": "p", "modelId": "m"}}));
}

#[test]
fn clamps_thinking_levels() {
    use ThinkingLevel::*;
    assert_eq!(High.clamp_to(&[Off, Low, Medium]), Medium);
    assert_eq!(Minimal.clamp_to(&[Low, High]), Low);
    assert_eq!(Max.clamp_to(&[]), Off);
    assert_eq!(Low.clamp_to(&[Off, Low]), Low);
}

#[test]
fn provider_names_match_the_web() {
    assert_eq!(provider_display_name("openai"), "OpenAI");
    assert_eq!(provider_display_name("my-custom_ai"), "My Custom AI");
    assert_eq!(provider_display_name("aws-oauth"), "AWS OAuth");
}
