use super::super::testing::{Fixture, fixture, put};
use super::*;
use crate::fence::Counter;

#[tokio::test]
async fn a_conversation_is_created_resolved_and_edited() {
    let f = fixture().await;
    let id = "c1";
    let defaults = f.service.capture_defaults("p").await.unwrap();
    let document = f.document("coding").await;
    f.service
        .create_conversation(id, &document, defaults.fence.clone())
        .await
        .unwrap();
    let captured = f.service.capture_effective(id).await.unwrap();
    assert!(captured.fence.is_current());
    let settings = captured.view.settings().unwrap().clone();
    assert_eq!(settings["model"]["modelId"], "m");
    assert_eq!(f.service.summary(id)["agentProfile"], "coding");
    let layer = captured.view.conversation_document().unwrap().clone();
    let mutation = json!({
        "expectedRevision": layer.revision, "expectedDigest": layer.digest,
        "changes": {"reasoningLevel": "high"}, "resets": [],
    });
    let target = f.service.target(id).await.unwrap();
    f.service.save(&target, &mutation).await.unwrap();
    assert!(!captured.fence.is_current());
    let settings = f.service.effective(id).await.unwrap();
    assert_eq!(settings.settings().unwrap()["reasoningLevel"], "high");
    // The same revision twice is a conflict.
    let error = f.service.save(&target, &mutation).await.unwrap_err();
    assert_eq!(error, ConfigError::Conflict);
    f.service
        .configure_context(id, &json!({"instructions": "short"}))
        .await
        .unwrap();
    assert_eq!(
        f.service.context(id).await.unwrap().unwrap(),
        json!({"instructions": "short", "systemPrompt": null})
    );
    f.service.forget_conversation(id);
    assert!(!captured.fence.is_current());
}

#[tokio::test]
async fn an_untrusted_project_file_contributes_nothing() {
    let f = fixture().await;
    let path = f.project.join(".nerve/config/agent.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "{\"version\":2,\"schemaVersion\":1,\"revision\":1,\"overrides\":{\"reasoningLevel\":\"high\"}}",
    )
    .unwrap();
    let defaults = f.service.capture_defaults("p").await.unwrap();
    assert_eq!(defaults.project, json!({}));
}

#[tokio::test]
async fn creation_preferences_store_only_differences() {
    let f = fixture().await;
    let current = f.service.load_creation(&Target::User).await.unwrap();
    let digest = current.loaded().unwrap().digest.clone();
    let saved = f
        .service
        .save_creation(
            &Target::User,
            &json!({
                "expectedRevision": 0, "expectedDigest": digest,
                "changes": {"defaultAgentProfile": "coding"}, "resets": [],
            }),
        )
        .await
        .unwrap();
    assert_eq!(saved.value.document["overrides"], json!({}));
}

fn model(id: &str) -> Value {
    json!({"provider": "x", "modelId": id})
}

fn lead_document() -> Value {
    json!({"schemaVersion": 1, "revision": 0, "overrides": {}, "appliedProfile": null})
}

fn mutation(revision: u64, digest: &str, changes: Value, resets: &[&str]) -> Value {
    json!({"expectedRevision": revision, "expectedDigest": digest,
        "changes": changes, "resets": resets})
}

async fn layer(f: &Fixture, target: &Target) -> (u64, String) {
    let health = f.service.ensure_loaded(target).await.unwrap();
    let loaded = health.loaded().unwrap();
    (loaded.revision, loaded.digest.clone())
}

fn stored(path: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// The fixture with the lead conversation `lead`.
async fn lead() -> (Fixture, Target) {
    let f = fixture().await;
    put(&f.agent_path("lead"), &lead_document());
    let target = f.service.target("lead").await.unwrap();
    (f, target)
}

async fn settings(f: &Fixture, id: &str) -> Value {
    let view = f.service.effective(id).await.unwrap();
    view.settings().unwrap().clone()
}

#[tokio::test]
async fn initialization_checks_user_documents_only() {
    let f = fixture().await;
    put(&f.agent_path("broken"), &json!("{"));
    assert!(f.service.initialize().await.unwrap().is_empty());
    let creation = f
        .service
        .files()
        .paths
        .user_config_dir()
        .join("conversation-defaults.json");
    assert!(!creation.exists());
}

#[tokio::test]
async fn effective_settings_name_their_source_and_follow_saves() {
    let (f, _) = lead().await;
    f.trusted_user_agent(
        &json!({"schemaVersion": 1, "revision": 0, "overrides": {"model": model("m")}}),
    )
    .await;
    let view = f.service.effective("lead").await.unwrap();
    let Effective::Available { resolution, .. } = view else {
        panic!("unavailable");
    };
    assert_eq!(resolution.settings["model"], model("m"));
    assert_eq!(resolution.provenance["/model"].source, "user");
    let (revision, digest) = layer(&f, &Target::User).await;
    let change = mutation(revision, &digest, json!({"model": model("low")}), &[]);
    f.service.save(&Target::User, &change).await.unwrap();
    assert_eq!(settings(&f, "lead").await["model"], model("low"));
    let project = Target::Project("p".into());
    let change = mutation(0, "missing", json!({"model": model("m")}), &[]);
    let saved = f.service.save(&project, &change).await.unwrap();
    assert_eq!(saved.value.path, f.project_agent());
    let view = f.service.effective("lead").await.unwrap();
    let Effective::Available { resolution, .. } = view else {
        panic!("unavailable");
    };
    assert_eq!(resolution.provenance["/model"].source, "project");
}

#[tokio::test]
async fn concurrent_saves_and_external_edits_never_overwrite_divergent_files() {
    let f = fixture().await;
    let user = Target::User;
    let (_, digest) = layer(&f, &user).await;
    let first = mutation(0, &digest, json!({"model": model("low")}), &[]);
    let second = mutation(0, &digest, json!({"model": model("m")}), &[]);
    let (a, b) = tokio::join!(
        f.service.save(&user, &first),
        f.service.save(&user, &second)
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    let value = a.or(b).unwrap().value;
    let bytes = value.document.to_string();
    std::fs::write(&value.path, &bytes).unwrap();
    let change = mutation(
        value.revision,
        &value.digest,
        json!({"reasoningLevel": "low"}),
        &[],
    );
    let refused = f.service.save(&user, &change).await.unwrap_err();
    assert_eq!(refused, ConfigError::Conflict);
    assert_eq!(std::fs::read_to_string(&value.path).unwrap(), bytes);
}

#[tokio::test]
async fn health_is_strict_scoped_redacted_and_isolated() {
    let (f, _) = lead().await;
    let project = Target::Project("p".into());
    let typo = json!({"schemaVersion": 1, "revision": 0,
        "overrides": {"typo": "do not include this secret"}});
    let cases = [
        (json!("{"), "malformed-json", ""),
        (typo, "unknown-field", "/overrides/typo"),
        (
            json!({"schemaVersion": 2, "revision": 0, "overrides": {}}),
            "future-version",
            "/schemaVersion",
        ),
        (
            json!({"schemaVersion": 1.5, "revision": 0, "overrides": {}}),
            "invalid-value",
            "/schemaVersion",
        ),
    ];
    for (input, code, pointer) in cases {
        put(&f.project_agent(), &input);
        f.service.reload(&project, false, None).await.unwrap();
        let health = f.service.health();
        let issue = health.iter().find(|i| i["scope"] == "project").unwrap();
        assert_eq!(issue["code"], code);
        assert_eq!(issue["pointer"], pointer, "{code}");
        assert_eq!(issue["scopeId"], "p");
        assert!(!issue.to_string().contains("do not include this secret"));
        let view = f.service.effective("lead").await.unwrap();
        assert!(view.settings().is_some());
        assert!(view.diagnostics().iter().any(|i| i["scope"] == "project"));
    }
    // A newer disk format is named by the kind of file and what a reset does.
    put(
        &f.project_agent(),
        &json!({"version": 3, "schemaVersion": 1, "revision": 0, "overrides": {}}),
    );
    f.service.reload(&project, false, None).await.unwrap();
    let health = f.service.health();
    let issue = health.iter().find(|i| i["scope"] == "project").unwrap();
    let message = issue["message"].as_str().unwrap_or_default();
    assert!(message.contains("are unavailable; Remove"), "{issue}");

    let missing = f.service.effective("other").await.unwrap();
    assert!(missing.settings().is_none());
    assert!(
        missing
            .diagnostics()
            .iter()
            .any(|issue| { issue["code"] == "missing-required" && issue["scopeId"] == "other" })
    );
    assert!(!f.agent_path("other").exists());
}

#[tokio::test]
async fn a_child_has_a_strict_schema_and_snapshots_need_no_catalog() {
    let f = fixture().await;
    put(&f.agent_path("child-invalid"), &lead_document());
    let view = f.service.effective("child-invalid").await.unwrap();
    assert!(view.settings().is_none());
    let mut document = lead_document();
    document["appliedProfile"] = json!({
        "name": "deleted", "source": "user", "sourceDigest": "a".repeat(64),
        "instructions": "Snapshot",
        "recommendations": {"model": model("low")}, "requirements": {},
    });
    put(&f.agent_path("lead"), &document);
    let view = f.service.effective("lead").await.unwrap();
    let Effective::Available { resolution, .. } = view else {
        panic!("unavailable");
    };
    assert_eq!(resolution.settings["model"], model("low"));
    assert_eq!(resolution.provenance["/model"].source, "recommendation");
}

#[tokio::test]
async fn saves_keep_choices_under_requirements_and_reset_by_deleting() {
    let f = fixture().await;
    let mut document = lead_document();
    document["lastTransition"] = json!({"id": "transition", "kind": "plan-approval"});
    document["appliedProfile"] = json!({
        "name": "coding", "source": "builtin", "sourceDigest": "a".repeat(64),
        "instructions": "", "recommendations": {}, "requirements": {"model": model("m")},
    });
    put(&f.agent_path("lead"), &document);
    let target = f.service.target("lead").await.unwrap();
    // Reading leaves the legacy receipt where it is.
    let (_, digest) = layer(&f, &target).await;
    f.service.effective("lead").await.unwrap();
    assert_eq!(
        stored(&f.agent_path("lead"))["lastTransition"]["id"],
        "transition"
    );
    let metadata = mutation(0, &digest, json!({"revision": 900}), &[]);
    assert!(f.service.save(&target, &metadata).await.is_err());
    let changes = json!({"model": model("low"), "tools": {"web_fetch": {"enabled": false}}});
    let change = mutation(0, &digest, changes, &[]);
    let saved = f.service.save(&target, &change).await.unwrap().value;
    assert!(saved.document.get("lastTransition").is_none());
    assert_eq!(saved.document["overrides"]["model"], model("low"));
    assert_eq!(settings(&f, "lead").await["model"], model("m"));
    let resets = ["/overrides/tools/web_fetch", "/overrides/model"];
    let reset = mutation(1, &saved.digest, json!({}), &resets);
    let reset = f.service.save(&target, &reset).await.unwrap().value;
    assert_eq!(reset.document["overrides"], json!({}));
}

#[tokio::test]
async fn creation_preferences_layer_reject_unknown_fields_and_reset() {
    let f = fixture().await;
    let project = Target::Project("p".into());
    let available = f.service.creation_preferences(Some("p")).await.unwrap();
    assert_eq!(available["status"], "available");
    let changes = json!({"defaultAgentProfile": "explore", "scopedModels": [model("m")]});
    let change = mutation(0, "missing", changes, &[]);
    let saved = f
        .service
        .save_creation(&Target::User, &change)
        .await
        .unwrap();
    let change = mutation(0, "missing", json!({"scopedModels": [model("low")]}), &[]);
    f.service.save_creation(&project, &change).await.unwrap();
    let effective = f.service.creation_preferences(Some("p")).await.unwrap();
    assert_eq!(effective["overrides"]["defaultAgentProfile"], "explore");
    assert_eq!(
        effective["overrides"]["scopedModels"],
        json!([model("low")])
    );
    let resets = ["/overrides/defaultAgentProfile"];
    let reset = mutation(1, &saved.value.digest, json!({}), &resets);
    f.service
        .save_creation(&Target::User, &reset)
        .await
        .unwrap();
    let effective = f.service.creation_preferences(Some("p")).await.unwrap();
    assert_eq!(effective["overrides"]["defaultAgentProfile"], "coding");
    let unsupported = mutation(2, "missing", json!({"unsupported": true}), &[]);
    let refused = f.service.save_creation(&Target::User, &unsupported).await;
    assert!(refused.is_err());
}

#[tokio::test]
async fn a_lost_or_unwritable_summary_cache_is_harmless() {
    let (f, target) = lead().await;
    let cache = f.service.files().paths.summaries();
    put(&cache, &json!("{"));
    f.service.initialize().await.unwrap();
    assert_eq!(f.service.summary("unopened"), json!({}));
    let (_, digest) = layer(&f, &target).await;
    let change = mutation(0, &digest, json!({"model": model("m")}), &[]);
    f.service.save(&target, &change).await.unwrap();
    f.service.effective("lead").await.unwrap();
    assert_eq!(f.service.summary("lead")["model"], model("m"));
    assert!(f.service.flush_summaries().await);
    std::fs::remove_file(&cache).unwrap();
    let restarted = f.restarted();
    restarted.initialize().await.unwrap();
    assert_eq!(restarted.summary("lead"), json!({}));
    assert!(
        restarted
            .effective("lead")
            .await
            .unwrap()
            .settings()
            .is_some()
    );
    restarted.forget_conversation("lead");
    assert_eq!(restarted.summary("lead"), json!({}));
    // A directory where the cache belongs: the save is still acknowledged.
    let _ = std::fs::remove_file(&cache);
    std::fs::create_dir_all(&cache).unwrap();
    let (revision, digest) = layer(&f, &target).await;
    let change = mutation(revision, &digest, json!({"reasoningLevel": "high"}), &[]);
    f.service.save(&target, &change).await.unwrap();
}

#[tokio::test]
async fn a_resource_generation_change_makes_captures_stale() {
    let (f, _) = lead().await;
    let captured = f.service.capture_effective("lead").await.unwrap();
    assert!(captured.fence.is_current());
    f.service.invalidate_resources();
    assert!(!captured.fence.is_current());
}

#[tokio::test]
async fn creation_checks_the_role_the_launch_fence_and_an_existing_document() {
    let f = fixture().await;
    let mut document = lead_document();
    document["revision"] = 1.into();
    let refused = f
        .service
        .create_conversation("child-new", &document, Fence::new())
        .await;
    assert!(refused.is_err(), "a child needs frozen defaults");
    let user = json!({"model": model("low")});
    let frozen =
        crate::agent::resolve::freeze_child_preferences(&crate::agent::resolve::ResolveOptions {
            user: Some(&user),
            ..Default::default()
        })
        .unwrap();
    document["frozenDefaults"] = frozen;
    f.service
        .create_conversation("child-new", &document, Fence::new())
        .await
        .unwrap();
    let first = settings(&f, "child-new").await;
    assert_eq!(first["model"], model("low"));
    let again = f
        .service
        .create_conversation("child-new", &document, Fence::new())
        .await;
    assert!(again.is_err());
    assert_eq!(settings(&f, "child-new").await, first);

    // The user may change the settings of a sub-agent, but not let it delegate.
    let target = f.service.target("child-new").await.unwrap();
    let changes = json!({"permissionRuleSetId": "read_only", "reasoningLevel": "high"});
    let (revision, digest) = layer(&f, &target).await;
    let change = mutation(revision, &digest, changes, &[]);
    f.service.save(&target, &change).await.unwrap();
    let edited = settings(&f, "child-new").await;
    assert_eq!(edited["permissionRuleSetId"], "read_only");
    assert_eq!(edited["model"], first["model"]);
    let delegate = json!({"tools": {"subagents": {"enabled": true}}});
    let (revision, digest) = layer(&f, &target).await;
    let change = mutation(revision, &digest, delegate, &[]);
    assert!(f.service.save(&target, &change).await.is_err());

    let generation = Counter::default();
    let mut stale = Fence::new();
    stale.watch(&generation);
    generation.bump();
    let mut lead = lead_document();
    lead["revision"] = 1.into();
    let refused = f
        .service
        .create_conversation("new-lead", &lead, stale)
        .await;
    assert!(refused.is_err());
    let view = f.service.effective("new-lead").await.unwrap();
    assert!(view.settings().is_none());
}

#[tokio::test]
async fn a_deleted_conversation_neither_fails_later_saves_nor_returns() {
    let (f, _) = lead().await;
    let captured = f.service.capture_effective("lead").await.unwrap();
    f.service.forget_conversation("lead");
    assert!(!captured.fence.is_current());
    let (_, digest) = layer(&f, &Target::User).await;
    let change = mutation(0, &digest, json!({"model": model("low")}), &[]);
    let saved = f.service.save(&Target::User, &change).await.unwrap();
    assert_eq!(saved.value.revision, 1);
    assert_eq!(f.service.summary("lead"), json!({}));
}

#[tokio::test]
async fn startup_reports_invalid_user_files() {
    let f = fixture().await;
    f.trusted_user_agent(
        &json!({"schemaVersion": 1, "revision": 0, "overrides": {"unexpected": true}}),
    )
    .await;
    let diagnostics = f.service.initialize().await.unwrap();
    let codes: Vec<_> = diagnostics.iter().map(|i| i["code"].clone()).collect();
    assert_eq!(codes, [json!("unknown-field")]);
}

#[tokio::test]
async fn an_unsupported_pair_is_refused_and_a_cross_layer_one_is_fitted() {
    let (f, target) = lead().await;
    f.trusted_user_agent(
        &json!({"schemaVersion": 1, "revision": 0, "overrides": {"model": model("m")}}),
    )
    .await;
    let (_, digest) = layer(&f, &target).await;
    let pair = json!({"model": model("low"), "reasoningLevel": "high"});
    let refused = f
        .service
        .save(&target, &mutation(0, &digest, pair, &[]))
        .await;
    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("Unsupported explicit")
    );
    assert_eq!(stored(&f.agent_path("lead"))["revision"], 0);
    // The level alone is fitted to the model another layer chooses.
    f.trusted_user_agent(
        &json!({"schemaVersion": 1, "revision": 0, "overrides": {"model": model("low")}}),
    )
    .await;
    f.service.reload(&Target::User, false, None).await.unwrap();
    let alone = mutation(0, &digest, json!({"reasoningLevel": "high"}), &[]);
    let saved = f.service.save(&target, &alone).await.unwrap();
    assert_eq!(saved.value.document["overrides"]["reasoningLevel"], "high");
    let view = f.service.effective("lead").await.unwrap();
    let Effective::Available { resolution, .. } = view else {
        panic!("unavailable");
    };
    assert_eq!(resolution.settings["reasoningLevel"], "low");
    let provenance = &resolution.provenance["/reasoningLevel"];
    assert_eq!(provenance.source, "conversation");
    assert!(provenance.adjusted);
    assert_eq!(resolution.diagnostics.len(), 1);
    assert_eq!(resolution.diagnostics[0].code, "reasoning-adjusted");
    assert_eq!(resolution.diagnostics[0].pointer, "/reasoningLevel");
}

#[tokio::test]
async fn context_edits_stay_with_the_conversation_and_survive_a_profile_change() {
    let (f, target) = lead().await;
    assert!(f.service.peek_context(&target).is_none());
    let patch = json!({"instructions": "Local instructions", "systemPrompt": "Custom base"});
    f.service.configure_context("lead", &patch).await.unwrap();
    assert_eq!(f.service.peek_context(&target).unwrap(), patch);
    let health = f.service.ensure_loaded(&target).await.unwrap();
    let loaded = health.loaded().unwrap();
    let expected = Expected {
        revision: loaded.revision,
        digest: loaded.digest.clone(),
    };
    let applied = json!({"name": "coding", "source": "builtin", "sourceDigest": "0".repeat(64),
        "instructions": "Separate profile instructions",
        "recommendations": {}, "requirements": {}});
    f.service
        .commit_profile("lead", expected, applied, json!({}), Fence::new())
        .await
        .unwrap();
    assert_eq!(f.service.peek_context(&target).unwrap(), patch);
    let choice = json!({"model": model("m")});
    let refused = f.service.configure_context("lead", &choice).await;
    assert!(refused.is_err());
    let cleared = json!({"instructions": null, "systemPrompt": null});
    f.service.configure_context("lead", &cleared).await.unwrap();
    assert_eq!(f.service.context("lead").await.unwrap().unwrap(), cleared);
    put(&f.agent_path("broken"), &json!("{"));
    assert!(!matches!(f.service.context("broken").await, Ok(Some(_))));
    let repair = json!({"instructions": "Do not repair implicitly"});
    let refused = f.service.configure_context("broken", &repair).await;
    assert!(refused.is_err());
}

fn overrides(value: Value) -> Value {
    json!({"schemaVersion": 1, "revision": 0, "overrides": value})
}

#[tokio::test]
async fn inherited_baselines_exclude_the_edited_scope_and_requirements() {
    let f = fixture().await;
    f.trusted_user_agent(&overrides(json!({"model": model("m")})))
        .await;
    let mut document = lead_document();
    document["appliedProfile"] = json!({
        "name": "coding", "source": "builtin", "sourceDigest": "a".repeat(64),
        "instructions": "", "recommendations": {"retry": {"enabled": false}},
        "requirements": {"permissionRuleSetId": "locked"},
    });
    document["overrides"] = json!({"model": model("m")});
    put(&f.agent_path("lead"), &document);
    let project = Target::Project("p".into());
    let read = f.service.get_scope(&project).await.unwrap();
    assert_eq!(read["inherited"]["model"], model("m"), "{read}");
    let target = f.service.target("lead").await.unwrap();
    let read = f.service.get_scope(&target).await.unwrap();
    assert_eq!(read["inherited"]["retry"]["enabled"], false, "{read}");
    assert_ne!(read["inherited"]["permissionRuleSetId"], "locked");
    assert_eq!(read["overrides"], json!({"model": model("m")}));
    let changes = json!({"defaultAgentProfile": "planning", "scopedModels": [model("m")]});
    let change = mutation(0, "missing", changes.clone(), &[]);
    f.service
        .save_creation(&Target::User, &change)
        .await
        .unwrap();
    let creation = f.service.get_creation(&project).await.unwrap();
    assert_eq!(creation["inherited"], changes, "{creation}");
    let creation = f.service.get_creation(&Target::User).await.unwrap();
    assert_eq!(
        creation["inherited"],
        json!({"defaultAgentProfile": "coding", "scopedModels": []})
    );
}

#[tokio::test]
async fn saving_removes_values_that_only_repeat_the_lower_layers() {
    let f = fixture().await;
    let redundant = json!({"model": model("m"), "tools": {"web_search": {"enabled": true}}});
    f.trusted_user_agent(&overrides(redundant.clone())).await;
    let user = Target::User;
    let (_, digest) = layer(&f, &user).await;
    let change = mutation(0, &digest, json!({}), &[]);
    let saved = f.service.save(&user, &change).await.unwrap();
    assert_eq!(
        saved.value.document["overrides"],
        json!({"model": model("m")})
    );
    put(&f.project_agent(), &overrides(redundant));
    let project = Target::Project("p".into());
    let (_, digest) = layer(&f, &project).await;
    let change = mutation(0, &digest, json!({}), &[]);
    let saved = f.service.save(&project, &change).await.unwrap();
    assert_eq!(saved.value.document["overrides"], json!({}));
}

#[tokio::test]
async fn tool_settings_equal_to_the_inherited_ones_are_not_stored() {
    let (f, target) = lead().await;
    let python = |path: &str| {
        json!({"tools": {"python_exec":
        {"enabled": true, "settings": {"interpreterPath": path}}}})
    };
    f.trusted_user_agent(&overrides(python("x"))).await;
    let project = Target::Project("p".into());
    let change = mutation(0, "missing", python("x"), &[]);
    let first = f.service.save(&project, &change).await.unwrap();
    assert_eq!(first.value.document["overrides"], json!({}));
    let (_, digest) = layer(&f, &target).await;
    let change = mutation(0, &digest, python("x"), &[]);
    let saved = f.service.save(&target, &change).await.unwrap();
    assert_eq!(saved.value.document["overrides"], json!({}));
    let user = Target::User;
    let (_, digest) = layer(&f, &user).await;
    let z = json!({"tools": {"python_exec": {"settings": {"interpreterPath": "z"}}}});
    f.service
        .save(&user, &mutation(0, &digest, z, &[]))
        .await
        .unwrap();
    assert_eq!(
        settings(&f, "lead").await["tools"]["python_exec"],
        json!({"enabled": true, "settings": {"interpreterPath": "z"}})
    );
    let change = mutation(first.value.revision, &first.value.digest, python("y"), &[]);
    let changed = f.service.save(&project, &change).await.unwrap();
    assert_eq!(
        changed.value.document["overrides"],
        json!({"tools": {"python_exec": {"settings": {"interpreterPath": "y"}}}})
    );
}

#[tokio::test]
async fn an_equal_level_becomes_inherited_before_the_new_model_is_checked() {
    let (f, _) = lead().await;
    f.trusted_user_agent(&overrides(
        json!({"model": model("m"), "reasoningLevel": "high"}),
    ))
    .await;
    let project = Target::Project("p".into());
    let changes = json!({"model": model("low"), "reasoningLevel": "high"});
    let change = mutation(0, "missing", changes, &[]);
    let saved = f.service.save(&project, &change).await.unwrap();
    assert_eq!(
        saved.value.document["overrides"],
        json!({"model": model("low")})
    );
    let view = f.service.effective("lead").await.unwrap();
    let Effective::Available { resolution, .. } = view else {
        panic!("unavailable");
    };
    assert_eq!(resolution.settings["reasoningLevel"], "low");
    assert!(resolution.provenance["/reasoningLevel"].adjusted);
}

#[tokio::test]
async fn creation_saves_are_announced_but_loads_and_conflicts_are_not() {
    let f = fixture().await;
    let signals = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = signals.clone();
    f.service.subscribe(std::sync::Arc::new(move |event| {
        if let ServiceEvent::Changed(Domain::ConversationDefaults, target) = event {
            seen.lock().unwrap().push(target.clone());
        }
    }));
    let user = Target::User;
    f.service.load_creation(&user).await.unwrap();
    assert!(signals.lock().unwrap().is_empty());
    let change = mutation(0, "missing", json!({"scopedModels": [model("m")]}), &[]);
    f.service.save_creation(&user, &change).await.unwrap();
    assert_eq!(*signals.lock().unwrap(), [Target::User]);
    let stale = mutation(0, "missing", json!({"scopedModels": [model("low")]}), &[]);
    assert!(f.service.save_creation(&user, &stale).await.is_err());
    assert_eq!(*signals.lock().unwrap(), [Target::User]);
}

fn summary_entry(digit: char) -> Value {
    json!({"observedDigest": digit.to_string().repeat(64)})
}

#[tokio::test]
async fn a_lost_corrupt_or_newer_summary_cache_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("summaries.json");
    for bytes in [
        None,
        Some("{"),
        Some("{\"schemaVersion\":2,\"entries\":{}}"),
        Some("{\"schemaVersion\":1,\"entries\":{\"one\":{}}}"),
    ] {
        if let Some(bytes) = bytes {
            std::fs::write(&path, bytes).unwrap();
        }
        let cache = SummaryCache::new(path.clone());
        cache.load().await;
        assert_eq!(cache.get("one"), None);
    }
}

#[tokio::test]
async fn the_summary_cache_survives_a_reload_and_a_failed_write() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("summaries.json");
    let cache = SummaryCache::new(path.clone());
    // A directory where the file belongs: the flush fails and keeps the entry.
    std::fs::create_dir_all(&path).unwrap();
    cache.set("one", summary_entry('a'));
    assert!(!cache.flush().await);
    assert_eq!(cache.get("one"), Some(summary_entry('a')));
    std::fs::remove_dir(&path).unwrap();
    cache.set("two", summary_entry('b'));
    assert!(cache.flush().await);

    let reloaded = SummaryCache::new(path.clone());
    reloaded.load().await;
    assert_eq!(reloaded.get("two"), Some(summary_entry('b')));
    reloaded.remove("one");
    assert!(reloaded.flush().await);
    assert_eq!(stored(&path)["entries"].get("one"), None);
    std::fs::remove_file(&path).unwrap();
    let lost = SummaryCache::new(path);
    lost.load().await;
    assert_eq!(lost.get("two"), None);
}

#[tokio::test]
async fn loading_does_not_bring_back_an_entry_removed_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("summaries.json");
    let document = json!({"schemaVersion": 1, "entries": {"one": summary_entry('a')}});
    std::fs::write(&path, document.to_string()).unwrap();
    let cache = SummaryCache::new(path);
    cache.remove("one");
    cache.load().await;
    assert_eq!(cache.get("one"), None);
}

#[tokio::test]
async fn a_waiting_user_file_never_replaces_the_trusted_version() {
    let f = fixture().await;
    let layer = |digit: char| Layer {
        target: Target::User,
        path: "/u/agent.json".to_owned(),
        generation: 1,
        revision: 1,
        digest: digit.to_string().repeat(64),
        document: json!({"schemaVersion": 1, "revision": 1, "overrides": {}}),
    };
    let trust = |digit: char| {
        crate::schema::decode(&json!({
            "kind": "capabilities", "projectId": null, "resourceKey": "/u/agent.json",
            "name": null, "status": "trusted",
            "contentDigest": to_trusted_digest(&digit.to_string().repeat(64)),
        }))
        .unwrap()
    };
    // Nothing trusted yet: the file is skipped.
    let (kept, pending) = f.service.user_layer(layer('a'));
    assert!(kept.is_none() && pending);
    let store = &f.service.files().trust;
    store.decide(trust('a'), None).await.unwrap();
    assert!(!f.service.user_layer(layer('a')).1);
    // A hand edit waits; the trusted version stays in effect.
    let (kept, pending) = f.service.user_layer(layer('b'));
    assert!(pending);
    assert_eq!(kept.unwrap().digest, layer('a').digest);
    store.decide(trust('b'), None).await.unwrap();
    let (kept, _) = f.service.user_layer(layer('b'));
    assert_eq!(kept.unwrap().digest, layer('b').digest);
}

#[tokio::test]
async fn project_capabilities_take_part_in_resolution_and_health_reload() {
    let (f, target) = lead().await;
    let path = f.project.join(".nerve/config/capabilities.json");
    let project = Target::Project("p".into());
    let document = json!({"schemaVersion": 4, "overrides": {
        "tools": {"web_search": {"enabled": false}}
    }});
    put(&path, &document);
    let digest = crate::trust::bytes_digest(&std::fs::read(&path).unwrap());
    let decision = crate::schema::decode(&json!({
        "kind": "capabilities", "projectId": "p", "resourceKey": path.to_string_lossy(),
        "name": null, "status": "trusted", "contentDigest": digest,
    }))
    .unwrap();
    f.service
        .files()
        .trust
        .decide(decision, None)
        .await
        .unwrap();
    let enabled = async || {
        let view = f.service.effective("lead").await.unwrap();
        view.settings().unwrap()["tools"]["web_search"]["enabled"].clone()
    };
    assert_eq!(enabled().await, json!(false));
    let inherited = f.service.inherited_settings(&target).await.unwrap();
    assert_eq!(inherited["tools"]["web_search"]["enabled"], false);
    let (revision, digest) = layer(&f, &target).await;
    let changes = json!({"tools": {"web_search": {"enabled": true}}});
    let change = mutation(revision, &digest, changes, &[]);
    f.service.save(&target, &change).await.unwrap();
    assert_eq!(enabled().await, json!(true));
    // A newer file is left alone and contributes nothing; the conversation keeps its choice.
    put(&path, &json!({"schemaVersion": 5, "overrides": {}}));
    f.service.reload(&project, false, None).await.unwrap();
    assert_eq!(enabled().await, json!(true));
    let inherited = f.service.inherited_settings(&target).await.unwrap();
    assert_ne!(inherited["tools"]["web_search"]["enabled"], false);
}
