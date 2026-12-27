use super::*;
use crate::agent::documents::Target;
use crate::agent::testing::{Fixture, fixture};
use crate::fence::Fence;

async fn started() -> (Fixture, ProfileTransitions) {
    let f = fixture().await;
    let document = f.document("coding").await;
    f.service
        .create_conversation("c1", &document, Fence::new())
        .await
        .unwrap();
    let transitions = ProfileTransitions::new(f.service.clone());
    (f, transitions)
}

async fn confirmation(transitions: &ProfileTransitions, name: &str) -> Transition {
    let result = transitions.preview("c1", name).await;
    assert_eq!(result["status"], "ready", "{result}");
    let preview = &result["preview"];
    Transition {
        conversation_id: "c1".into(),
        target_name: name.into(),
        target_digest: preview["targetProfile"]["digest"].as_str().unwrap().into(),
        expected: Expected {
            revision: preview["expectedRevision"].as_u64().unwrap(),
            digest: preview["expectedDigest"].as_str().unwrap().into(),
        },
        plan_approval: false,
        reapply: false,
        choices: Value::Null,
    }
}

#[tokio::test]
async fn a_confirmed_switch_writes_once_and_a_stale_one_asks_again() {
    let (_f, transitions) = started().await;
    let input = confirmation(&transitions, "planning").await;
    let applied = transitions.apply(&input).await.unwrap();
    assert_eq!(applied["status"], "applied", "{applied}");
    assert_eq!(applied["effective"]["appliedProfile"]["name"], "planning");
    assert_eq!(applied["source"]["revision"], 2);

    let stale = transitions.apply(&input).await.unwrap();
    assert_eq!(stale["status"], "refresh_required");
    assert_eq!(stale["reason"], "configuration_changed");
    assert_eq!(stale["preview"]["expectedRevision"], 2);

    let changed = Transition {
        target_digest: format!("sha256:{}", "0".repeat(64)),
        ..confirmation(&transitions, "coding").await
    };
    let result = transitions.apply(&changed).await.unwrap();
    assert_eq!(result["reason"], "target_changed");
}

#[tokio::test]
async fn an_unknown_target_or_choice_is_refused() {
    let (_f, transitions) = started().await;
    let missing = transitions.preview("c1", "absent").await;
    assert_eq!(missing["reason"], "target_unavailable");
    let mut input = confirmation(&transitions, "planning").await;
    input.choices = json!({"permissionRuleSetId": "autonomous"});
    assert!(transitions.apply(&input).await.is_err());
}

fn profile(name: &str, extra: Value) -> Value {
    let mut profile = json!({"schemaVersion": 1, "name": name, "whenToUse": name,
        "usableBy": "lead", "instructions": ""});
    profile
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().cloned().unwrap_or_default());
    profile
}

async fn save(f: &Fixture, scope: &Target, name: &str, expected: &str, extra: Value) -> String {
    let definition = profile(name, extra);
    let saved = f.service.save_profile(scope, name, expected, definition);
    let saved = saved.await.unwrap();
    assert_eq!(saved["status"], "saved", "{saved}");
    saved["digest"].as_str().unwrap().into()
}

fn document(f: &Fixture) -> Value {
    serde_json::from_slice(&std::fs::read(f.agent_path("c1")).unwrap()).unwrap()
}

async fn choose(f: &Fixture, input: &Transition, changes: Value) {
    let target = f.service.target("c1").await.unwrap();
    let mutation = json!({"expectedRevision": input.expected.revision,
        "expectedDigest": input.expected.digest, "changes": changes, "resets": []});
    f.service.save(&target, &mutation).await.unwrap();
}

fn model(id: &str) -> Value {
    json!({"provider": "x", "modelId": id})
}

#[tokio::test]
async fn switching_replaces_one_contribution_and_keeps_explicit_choices() {
    let (f, transitions) = started().await;
    let input = confirmation(&transitions, "planning").await;
    let planning = transitions.apply(&input).await.unwrap();
    let settings = &planning["effective"]["resolution"]["settings"];
    assert_eq!(settings["permissionRuleSetId"], "planning", "{planning}");
    let before = document(&f);
    let input = confirmation(&transitions, "coding").await;
    let coding = transitions.apply(&input).await.unwrap();
    assert_eq!(coding["status"], "applied");
    let after = document(&f);
    assert_eq!(after["revision"], before["revision"].as_u64().unwrap() + 1);
    assert_eq!(after["overrides"], before["overrides"]);
    let settings = &coding["effective"]["resolution"]["settings"];
    assert_eq!(settings["permissionRuleSetId"], "autonomous");
    assert_eq!(settings["model"]["modelId"], "m");
}

#[tokio::test]
async fn plan_choices_and_the_snapshot_commit_in_one_revision() {
    let (f, transitions) = started().await;
    let required = json!({"requirements": {"model": model("m"), "reasoningLevel": "high",
        "permissionRuleSetId": "read_only"}});
    save(&f, &Target::User, "locked", "missing", required).await;
    let before = document(&f);
    let plan = |input: Transition, choices: Value| Transition {
        plan_approval: true,
        choices,
        ..input
    };
    let input = confirmation(&transitions, "locked").await;
    let other = plan(input, json!({"model": model("low")}));
    let conflict = transitions.apply(&other).await.unwrap();
    assert_eq!(conflict["reason"], "requirement_conflict", "{conflict}");
    assert_eq!(document(&f), before);
    let escalating = json!({"model": model("m"), "permissionRuleSetId": "autonomous"});
    let input = confirmation(&transitions, "locked").await;
    assert!(transitions.apply(&plan(input, escalating)).await.is_err());
    assert_eq!(document(&f), before);
    let choices = json!({"model": model("m"), "reasoningLevel": "high"});
    let input = confirmation(&transitions, "locked").await;
    let applied = transitions.apply(&plan(input, choices)).await.unwrap();
    assert_eq!(applied["status"], "applied", "{applied}");
    let after = document(&f);
    assert_eq!(after["revision"], before["revision"].as_u64().unwrap() + 1);
    assert_eq!(after["overrides"]["reasoningLevel"], "high");
    assert_eq!(after["appliedProfile"]["name"], "locked");
    // Permissions come from the requirement, never from the submitted choices.
    assert_eq!(
        after["overrides"]["permissionRuleSetId"],
        before["overrides"]["permissionRuleSetId"]
    );
    let settings = f.service.effective("c1").await.unwrap();
    assert_eq!(
        settings.settings().unwrap()["permissionRuleSetId"],
        "read_only"
    );
    assert!(after.get("lastTransition").is_none());
}

#[tokio::test]
async fn changed_targets_configuration_and_untrusted_shadows_never_substitute() {
    let (f, transitions) = started().await;
    let stale = confirmation(&transitions, "coding").await;
    let updated = json!({"instructions": "New instructions"});
    save(&f, &Target::User, "coding", "missing", updated).await;
    let changed = transitions.apply(&stale).await.unwrap();
    assert_eq!(changed["reason"], "target_changed", "{changed}");
    let current = confirmation(&transitions, "coding").await;
    choose(&f, &current, json!({"reasoningLevel": "high"})).await;
    let conflict = transitions.apply(&current).await.unwrap();
    assert_eq!(conflict["reason"], "configuration_changed", "{conflict}");
    // A project profile of the same name shadows the user's, and waits for review.
    let project = Target::Project("p".into());
    save(
        &f,
        &project,
        "coding",
        "missing",
        json!({"instructions": "Project"}),
    )
    .await;
    // Saving approved it; a change by hand does not.
    let mut edited = profile("coding", json!({"instructions": "Edited"}));
    edited["version"] = 3.into();
    let path = f.project.join(".nerve/agent-profiles/coding.json");
    crate::agent::testing::put(&path, &edited);
    let catalog = f.service.profiles().reload_catalog(&project, false).await;
    catalog.unwrap();
    let untrusted = transitions.preview("c1", "coding").await;
    assert_eq!(untrusted["reason"], "target_untrusted", "{untrusted}");
}

#[tokio::test]
async fn reapplying_is_digest_bound_and_replaces_only_the_applied_profile() {
    let (f, transitions) = started().await;
    let before = document(&f);
    let changed = json!({"instructions": "New frozen instructions",
        "requirements": {"permissionRuleSetId": "read_only"}});
    save(&f, &Target::User, "coding", "missing", changed).await;
    assert_eq!(document(&f)["appliedProfile"], before["appliedProfile"]);
    let wrong = Transition {
        reapply: true,
        ..confirmation(&transitions, "planning").await
    };
    let result = transitions.apply(&wrong).await.unwrap();
    assert_eq!(result["status"], "refresh_required", "{result}");
    assert_eq!(document(&f), before);
    let input = Transition {
        reapply: true,
        ..confirmation(&transitions, "coding").await
    };
    assert_ne!(
        input.target_digest,
        before["appliedProfile"]["sourceDigest"].as_str().unwrap()
    );
    let applied = transitions.apply(&input).await.unwrap();
    assert_eq!(applied["status"], "applied", "{applied}");
    let after = document(&f);
    assert_eq!(after["revision"], before["revision"].as_u64().unwrap() + 1);
    assert_eq!(
        after["appliedProfile"]["instructions"],
        "New frozen instructions"
    );
    assert_eq!(after["overrides"], before["overrides"]);
}

#[tokio::test]
async fn a_cross_layer_level_is_fitted_and_an_unsupported_requirement_refused() {
    let (f, transitions) = started().await;
    let input = confirmation(&transitions, "coding").await;
    choose(&f, &input, json!({"reasoningLevel": "high"})).await;
    let fitted = json!({"requirements": {"model": model("low")}});
    save(&f, &Target::User, "fitted", "missing", fitted).await;
    let unsupported = json!({"requirements": {"model": model("low"), "reasoningLevel": "high"}});
    save(&f, &Target::User, "unsupported", "missing", unsupported).await;
    let input = Transition {
        plan_approval: true,
        choices: json!({"reasoningLevel": "high"}),
        ..confirmation(&transitions, "fitted").await
    };
    let result = transitions.apply(&input).await.unwrap();
    assert_eq!(result["status"], "applied", "{result}");
    let resolution = &result["effective"]["resolution"];
    assert_eq!(resolution["settings"]["reasoningLevel"], "low");
    assert_eq!(
        resolution["provenance"]["/reasoningLevel"],
        json!({"source": "conversation", "adjusted": true})
    );
    assert_eq!(
        resolution["diagnostics"],
        json!([{"code": "reasoning-adjusted", "pointer": "/reasoningLevel"}])
    );
    let committed = document(&f);
    // The authored choice is not rewritten to its fitted value.
    assert_eq!(committed["overrides"]["reasoningLevel"], "high");
    for (name, choices) in [
        (
            "coding",
            json!({"model": model("low"), "reasoningLevel": "high"}),
        ),
        ("unsupported", Value::Null),
    ] {
        let input = Transition {
            plan_approval: true,
            choices,
            ..confirmation(&transitions, name).await
        };
        let blocked = transitions.apply(&input).await.unwrap();
        assert_eq!(
            blocked["reason"], "requirement_conflict",
            "{name}: {blocked}"
        );
        assert_eq!(document(&f), committed);
    }
}

/// A conversation `c2` without choices of its own, applying `applied`.
async fn second(f: &Fixture, user: Value, applied: Value) {
    let document = json!({"schemaVersion": 1, "revision": 1, "overrides": user});
    f.trusted_user_agent(&document).await;
    f.service.reload(&Target::User, false, None).await.unwrap();
    let document = json!({"schemaVersion": 1, "revision": 1, "overrides": {},
        "appliedProfile": applied});
    f.service
        .create_conversation("c2", &document, Fence::new())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_preview_lists_changed_values_and_unchanged_requirements() {
    let (f, transitions) = started().await;
    let requirements = json!({"permissionRuleSetId": "planning",
        "tools": {"plan_present": {"enabled": true}}});
    let planning = json!({"instructions": "Plan instructions", "requirements": requirements});
    let digest = save(&f, &Target::User, "draft", "missing", planning).await;
    let build = json!({"instructions": "Coding instructions", "enabled": false});
    save(&f, &Target::User, "build", "missing", build).await;
    let user = json!({"model": model("m"), "permissionRuleSetId": "autonomous",
        "tools": {"plan_present": {"enabled": true}}});
    let applied = json!({"name": "draft", "source": "user", "sourceDigest": digest,
        "instructions": "Plan instructions", "recommendations": {},
        "requirements": requirements});
    second(&f, user, applied).await;
    let same = transitions.preview("c2", "draft").await;
    assert_eq!(same["status"], "ready", "{same}");
    assert_eq!(same["preview"]["changedFields"], json!([]));
    let mut pointers: Vec<_> = same["preview"]["unchangedRequirements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["pointer"].as_str().unwrap())
        .collect();
    pointers.sort_unstable();
    assert_eq!(
        pointers,
        ["/permissionRuleSetId", "/tools/plan_present/enabled"]
    );
    let changed = transitions.preview("c2", "build").await;
    let preview = &changed["preview"];
    assert_eq!(preview["targetDefinition"]["enabled"], false, "{changed}");
    assert_eq!(
        preview["targetDefinition"]["instructions"],
        "Coding instructions"
    );
    assert_eq!(preview["targetDefinition"]["whenToUse"], "build");
    let fields = preview["changedFields"].as_array().unwrap();
    let field = |pointer: &str| fields.iter().find(|entry| entry["pointer"] == pointer);
    assert!(field("/model").is_none());
    assert_eq!(
        field("/appliedProfile/instructions").unwrap(),
        &json!({"pointer": "/appliedProfile/instructions",
            "before": "Plan instructions", "after": "Coding instructions"})
    );
    let unlocked = field("/tools/plan_present/enabled").unwrap();
    assert_eq!(unlocked["before"], true);
    assert_eq!(unlocked["after"], true);
    assert_eq!(unlocked["beforeSource"]["source"], "requirement");
    assert_eq!(unlocked["afterSource"]["source"], "user");
}

#[tokio::test]
async fn an_unsupported_required_level_is_shown_and_blocks_the_switch() {
    let (f, transitions) = started().await;
    let required = json!({"requirements": {"reasoningLevel": "high"}});
    save(&f, &Target::User, "unsupported", "missing", required).await;
    let user = json!({"model": model("low"), "reasoningLevel": "low"});
    second(&f, user, Value::Null).await;
    let preview = transitions.preview("c2", "unsupported").await;
    assert_eq!(preview["status"], "ready", "{preview}");
    let diagnostics = preview["preview"]["resolution"]["diagnostics"]
        .as_array()
        .unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|i| i["code"] == "unsupported-reasoning")
    );
    let input = Transition {
        conversation_id: "c2".into(),
        target_name: "unsupported".into(),
        target_digest: preview["preview"]["targetProfile"]["digest"]
            .as_str()
            .unwrap()
            .into(),
        expected: Expected {
            revision: preview["preview"]["expectedRevision"].as_u64().unwrap(),
            digest: preview["preview"]["expectedDigest"]
                .as_str()
                .unwrap()
                .into(),
        },
        plan_approval: false,
        reapply: false,
        choices: Value::Null,
    };
    let result = transitions.apply(&input).await.unwrap();
    assert_eq!(result["reason"], "requirement_conflict", "{result}");
    let target = f.service.target("c2").await.unwrap();
    let health = f.service.ensure_loaded(&target).await.unwrap();
    assert!(health.loaded().is_some());
}
