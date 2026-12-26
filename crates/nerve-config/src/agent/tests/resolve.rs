use indexmap::IndexMap;
use nerve_contracts::{ModelSelection, ThinkingLevel};
use serde_json::{Value, json};

use super::normalize::normalize_overrides;
use super::resolve::*;
use super::settings::{Mutation, apply_mutation, lead_settings};

fn model(id: &str) -> Value {
    json!({"provider": "p", "modelId": id})
}

#[test]
fn layers_skills_and_mcp_resolve_with_provenance() {
    let user = json!({"model": model("a"), "skills": {"nerve": {"x": true}}, "mcpServers": {"defaults": false}});
    let conversation =
        json!({"skills": {"defaults": {"nerve": false}}, "mcpServers": {"servers": {"one": true}}});
    let eligible: IndexMap<String, Vec<String>> = [("nerve".into(), vec!["x".into(), "y".into()])]
        .into_iter()
        .collect();
    let servers = ["one".to_owned(), "two".to_owned()];
    let resolved = resolve(&ResolveOptions {
        user: Some(&user),
        conversation: Some(&conversation),
        eligible_skills: Some(&eligible),
        eligible_mcp_servers: Some(&servers),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        resolved.settings["skills"]["nerve"],
        json!({"x": false, "y": false})
    );
    assert_eq!(
        resolved.settings["mcpServers"]["servers"],
        json!({"one": true, "two": false})
    );
    assert_eq!(
        resolved.provenance["/skills/nerve/x"].source,
        "conversation"
    );
    assert_eq!(resolved.provenance["/model"].source, "user");
    assert!(resolved.diagnostics.is_empty());
}

#[test]
fn reasoning_is_fitted_only_across_layers() {
    let clamp = |_: &ModelSelection, _: ThinkingLevel| ThinkingLevel::Off;
    let user = json!({"reasoningLevel": "high"});
    let conversation = json!({"model": model("a")});
    let mixed = resolve(&ResolveOptions {
        user: Some(&user),
        conversation: Some(&conversation),
        clamp_thinking: Some(&clamp),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(mixed.settings["reasoningLevel"], "off");
    assert!(mixed.has("reasoning-adjusted"));
    let pair = json!({"model": model("a"), "reasoningLevel": "high"});
    let same = resolve(&ResolveOptions {
        user: Some(&pair),
        clamp_thinking: Some(&clamp),
        ..Default::default()
    })
    .unwrap();
    assert!(same.has("unsupported-reasoning"));
}

#[test]
fn children_have_no_delegation_and_requirements_win() {
    let profile = ProfileLayers {
        name: "explore".into(),
        recommendations: json!({}),
        requirements: json!({"permissionRuleSetId": "read-only"}),
    };
    let user = json!({"model": model("a"), "tools": {"subagents": {"enabled": true}}});
    let resolved = resolve(&ResolveOptions {
        child: true,
        user: Some(&user),
        applied_profile: Some(&profile),
        ..Default::default()
    })
    .unwrap();
    assert!(resolved.settings["tools"].get("subagents").is_none());
    assert_eq!(resolved.settings["permissionRuleSetId"], "read-only");
    assert_eq!(
        resolved.provenance["/permissionRuleSetId"]
            .profile
            .as_deref(),
        Some("explore")
    );
    let frozen = freeze_child_preferences(&ResolveOptions {
        user: Some(&user),
        applied_profile: Some(&profile),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(frozen["permissionRuleSetId"], "autonomous");
}

#[test]
fn sparse_documents_keep_a_masking_default() {
    let inherited = json!({"retry": {"maxRetries": 3}, "skills": {"defaults": {"nerve": false}, "nerve": {"x": true}}});
    let overrides = json!({"retry": {"maxRetries": 3}, "skills": {"defaults": {"nerve": false}}});
    assert_eq!(
        normalize_overrides(&overrides, &inherited).unwrap(),
        json!({"skills": {"defaults": {"nerve": false}}})
    );
}

#[test]
fn mutations_respect_locks_and_merge_units() {
    let current = json!({"model": model("a"), "retry": {"maxRetries": 1}});
    let changes = json!({"reasoningLevel": "low"});
    let resets = ["/overrides/retry/maxRetries".to_owned()];
    let next = apply_mutation(
        &current,
        Mutation {
            changes: &changes,
            resets: &resets,
        },
        &json!({}),
        false,
    )
    .unwrap();
    assert_eq!(
        next,
        lead_settings(&json!({"model": model("a"), "reasoningLevel": "low"})).unwrap()
    );
    let bad = |changes: Value, resets: &[&str], requirements: Value| {
        let resets: Vec<String> = resets.iter().map(|s| (*s).to_owned()).collect();
        apply_mutation(
            &current,
            Mutation {
                changes: &changes,
                resets: &resets,
            },
            &requirements,
            false,
        )
        .unwrap_err()
        .to_string()
    };
    assert_eq!(
        bad(json!({}), &["/overrides/model/modelId"], json!({})),
        "Reset must target a canonical merge unit"
    );
    assert_eq!(
        bad(json!({}), &["/overrides/nothing"], json!({})),
        "Unknown reset path"
    );
    assert_eq!(
        bad(changes.clone(), &[], json!({"reasoningLevel": "high"})),
        "Required field is not editable"
    );
    assert_eq!(
        bad(changes, &["/overrides/reasoningLevel"], json!({})),
        "Overlapping mutation operations"
    );
}

#[test]
fn a_frozen_child_preference_is_fitted_to_the_model() {
    let user = json!({"reasoningLevel": "high"});
    let profile = ProfileLayers {
        name: "child".into(),
        recommendations: json!({"model": model("low")}),
        requirements: json!({}),
    };
    let clamp = |_: &ModelSelection, _: ThinkingLevel| ThinkingLevel::Low;
    let frozen = freeze_child_preferences(&ResolveOptions {
        user: Some(&user),
        applied_profile: Some(&profile),
        clamp_thinking: Some(&clamp),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(frozen["reasoningLevel"], "low");
}
