use super::*;

#[test]
fn parses_profile_entries() {
    let p = Profile::from_json(&json!({
        "name": "code-review", "source": "project", "digest": "d",
        "trustState": "needs_review", "applicable": true, "diagnostics": [],
        "definition": { "usableBy": "subagent", "enabled": false }
    }))
    .unwrap();
    assert_eq!(p.label, "Code review");
    assert!(!p.usable_by_lead && p.usable_by_subagent);
    assert!(!p.default_enabled && p.needs_review);
    assert!(p.error.is_some());
    let ok = Profile::from_json(&json!({
        "name": "coding", "digest": "d", "trustState": "trusted", "applicable": true,
        "diagnostics": [], "definition": { "label": "Coding", "usableBy": "lead" }
    }))
    .unwrap();
    assert!(ok.error.is_none() && ok.usable_by_lead && !ok.usable_by_subagent);
}

fn model(provider: &str, id: &str, faux: bool) -> ModelInfo {
    serde_json::from_value(json!({
        "provider": provider, "modelId": id, "name": id, "api": "test",
        "reasoning": false, "input": ["text"], "contextWindow": 1000,
        "maxOutputTokens": 100, "faux": faux, "label": id,
        "supportedThinkingLevels": [], "defaultThinkingLevel": "off"
    }))
    .unwrap()
}

#[test]
fn offers_keyless_dev_models_outside_the_scope() {
    let models = [
        model("anthropic", "opus", false),
        model("openai", "gpt", false),
        model("nerve-dev", "scripted-bench", true),
    ];
    let configured: HashSet<String> = ["anthropic".to_string(), "openai".to_string()].into();
    let scoped = [ModelRef {
        provider: "anthropic".into(),
        model_id: "opus".into(),
    }];
    let ids = |list: Vec<&ModelInfo>| list.iter().map(|m| m.model_id.clone()).collect::<Vec<_>>();
    assert_eq!(
        ids(usable_models(&models, Some(&configured), &scoped)),
        ["opus", "scripted-bench"]
    );
    assert_eq!(
        ids(usable_models(&models, Some(&HashSet::new()), &[])),
        ["scripted-bench"]
    );
}

#[test]
fn a_change_shows_in_the_view_before_the_server_answers() {
    let mut view = AgentView::default();
    apply_locally(
        &mut view,
        &[("/skills/project/qa".to_string(), json!(true))],
        &[],
    );
    assert!(view.resolution.skill_enabled("project", "qa"));
    assert_eq!(view.overrides["skills"]["project"]["qa"], json!(true));
    apply_locally(&mut view, &[], &["/skills/project/qa".to_string()]);
    assert!(view.overrides["skills"]["project"].get("qa").is_none());
}
