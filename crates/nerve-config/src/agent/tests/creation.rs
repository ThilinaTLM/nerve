use super::*;
use crate::agent::testing::fixture;
use crate::fence::Fence;

struct AnyRules;

#[async_trait]
impl ChildPermission for AnyRules {
    async fn validate(&self, _: &str) -> Result<()> {
        Ok(())
    }
}

fn request(parent: Option<&str>) -> CreationRequest {
    CreationRequest {
        project_id: "p".into(),
        parent_id: parent.map(str::to_owned),
        overrides: json!({
            "model": {"provider": "x", "modelId": "m"},
            "tools": {"subagents": {"enabled": true}},
            "subagents": {"explore": {"model": {"provider": "x", "modelId": "m"}}},
        }),
        instructions: Some("extra".into()),
        ..CreationRequest::default()
    }
}

#[tokio::test]
async fn a_lead_and_its_child_are_created_once_and_forked() {
    let f = fixture().await;
    let creation = Creation::new(f.service.clone(), None, Arc::new(AnyRules));
    creation.initialize("c1", &request(None)).await.unwrap();
    creation.initialize("c1", &request(None)).await.unwrap();
    let context = f.service.context("c1").await.unwrap().unwrap();
    assert_eq!(context["instructions"], "extra");

    let untrusted = creation.initialize("child1", &request(Some("c1"))).await;
    assert!(untrusted.is_err(), "a child needs a launch selection");
    let usable = creation.usable_profiles("c1").await.unwrap();
    let profile = usable.first().expect("a usable sub-agent profile");
    let application = creation.resolve_profile("c1", profile).await.unwrap();
    let child = CreationRequest {
        application: Some(application),
        overrides: Value::Null,
        ..request(Some("c1"))
    };
    creation.initialize("child1", &child).await.unwrap();
    let view = f.service.effective_view("child1").await.unwrap();
    assert_eq!(view["role"], "child", "{view}");

    creation.copy_documents("c1", "c2").await.unwrap();
    assert!(creation.copy_documents("c1", "c2").await.is_err());
}

async fn launched(f: &crate::agent::testing::Fixture) -> (Creation, CreationRequest) {
    let creation = Creation::new(f.service.clone(), None, Arc::new(AnyRules));
    let mut lead = request(None);
    lead.system_prompt = Some("Parent-only base".into());
    creation.initialize("c1", &lead).await.unwrap();
    let application = creation.resolve_profile("c1", "explore").await.unwrap();
    let child = CreationRequest {
        project_id: "p".into(),
        parent_id: Some("c1".into()),
        application: Some(application),
        ..CreationRequest::default()
    };
    (creation, child)
}

#[tokio::test]
async fn a_child_never_copies_the_parents_context_and_keeps_only_its_own() {
    let f = fixture().await;
    let (creation, mut child) = launched(&f).await;
    child.instructions = Some("Child-local context".into());
    child.system_prompt = Some("Child custom base".into());
    creation.initialize("child1", &child).await.unwrap();
    assert_eq!(
        f.service.context("child1").await.unwrap().unwrap(),
        json!({"instructions": "Child-local context", "systemPrompt": "Child custom base"})
    );
    let effective = f.service.effective("child1").await.unwrap();
    let settings = effective.settings().unwrap();
    assert!(settings.get("subagents").is_none_or(Value::is_null));
    assert!(creation.usable_profiles("child1").await.is_err());
}

#[tokio::test]
async fn a_launch_revalidates_enablement_after_the_selection() {
    let f = fixture().await;
    let (creation, child) = launched(&f).await;
    let layer = f.service.effective("c1").await.unwrap();
    let layer = layer.conversation_document().unwrap();
    let mutation = json!({
        "expectedRevision": layer.revision, "expectedDigest": layer.digest,
        "changes": {"subagents": {"explore": {"enabled": false}}}, "resets": [],
    });
    let target = f.service.target("c1").await.unwrap();
    f.service.save(&target, &mutation).await.unwrap();
    let refused = creation.initialize("child1", &child).await.unwrap_err();
    assert!(refused.to_string().contains("disabled"), "{refused}");
}

#[tokio::test]
async fn children_cannot_execute_restricted_tools() {
    let f = fixture().await;
    let (creation, child) = launched(&f).await;
    creation.initialize("child1", &child).await.unwrap();
    let source = crate::permissions::tests::source_of(&f);
    for tool in [
        "ask_user",
        "plan_present",
        "subagent_prompt",
        "subagent_stop",
    ] {
        let call = crate::permissions::AdmissionRequest {
            tool_call_id: "call".into(),
            conversation_id: "child1".into(),
            tool_name: tool.into(),
            args: json!({}),
            cwd: "/".into(),
            target: json!({}),
            capture_id: None,
        };
        let admission = source.prepare(call).await.unwrap();
        let crate::permissions::Decision::Policy { supervision, .. } = admission.check() else {
            panic!("{tool}: {:?}", admission.check());
        };
        let decision = serde_json::to_value(supervision.decision).unwrap();
        assert_eq!(decision, "deny", "{tool}");
    }
}

#[tokio::test]
async fn project_defaults_take_drafts_and_follow_preferences_profiles_and_reloads() {
    let f = fixture().await;
    let creation = Creation::new(f.service.clone(), None, Arc::new(AnyRules));
    let user_file = f.user_agent();
    let document = |model: &str| {
        json!({"schemaVersion": 1, "revision": 1,
            "overrides": {"model": {"provider": "x", "modelId": model}}})
    };
    f.trusted_user_agent(&document("m")).await;
    let defaults = async |overrides: Value| {
        creation
            .resolve_project("p", None, &overrides)
            .await
            .unwrap()
    };
    let first = defaults(json!({})).await;
    assert_eq!(first["status"], "available", "{first}");
    assert_eq!(first["resolution"]["settings"]["model"]["modelId"], "m");
    assert_eq!(first["appliedProfile"]["name"], "coding");
    let low = json!({"model": {"provider": "x", "modelId": "low"}});
    let draft = defaults(low).await;
    assert_eq!(draft["resolution"]["settings"]["model"]["modelId"], "low");
    assert_eq!(defaults(json!({})).await, first);

    let planning = json!({"schemaVersion": 1, "name": "planning", "whenToUse": "Coding",
        "usableBy": "lead", "instructions": "Plan"});
    f.service
        .save_profile(&Target::User, "planning", "missing", planning.clone())
        .await
        .unwrap();
    let project = Target::Project("p".into());
    let preference = json!({"expectedRevision": 0, "expectedDigest": "missing",
        "changes": {"defaultAgentProfile": "planning"}, "resets": []});
    f.service
        .save_creation(&project, &preference)
        .await
        .unwrap();
    let changed = defaults(json!({})).await;
    assert_eq!(changed["appliedProfile"]["name"], "planning", "{changed}");
    f.trusted_user_agent(&document("low")).await;
    f.service.reload(&Target::User, false, None).await.unwrap();
    let reloaded = defaults(json!({})).await;
    assert_eq!(
        reloaded["resolution"]["settings"]["model"]["modelId"],
        "low"
    );

    crate::agent::testing::put(&user_file, &json!("not json"));
    f.service.reload(&Target::User, false, None).await.unwrap();
    let unavailable = defaults(json!({})).await;
    assert_eq!(unavailable["status"], "unavailable", "{unavailable}");
    assert!(!unavailable["diagnostics"].as_array().unwrap().is_empty());
    f.trusted_user_agent(&document("m")).await;
    f.service.reload(&Target::User, false, None).await.unwrap();
    assert_eq!(defaults(json!({})).await["status"], "available");
}

#[tokio::test]
async fn lead_creation_fits_an_inherited_equal_level_to_the_chosen_model() {
    let f = fixture().await;
    f.trusted_user_agent(&json!({"schemaVersion": 1, "revision": 0,
            "overrides": {"model": {"provider": "x", "modelId": "m"}, "reasoningLevel": "high"}}))
        .await;
    let creation = Creation::new(f.service.clone(), None, Arc::new(AnyRules));
    let low = json!({"provider": "x", "modelId": "low"});
    let lead = CreationRequest {
        project_id: "p".into(),
        overrides: json!({"model": low, "reasoningLevel": "high"}),
        ..CreationRequest::default()
    };
    creation.initialize("new", &lead).await.unwrap();
    let effective = f.service.effective("new").await.unwrap();
    assert_eq!(effective.settings().unwrap()["reasoningLevel"], "low");
    let document = effective.conversation_document().unwrap();
    assert_eq!(document.document["overrides"], json!({"model": low}));
}

#[tokio::test]
async fn a_child_keeps_its_frozen_settings_when_the_user_changes_theirs() {
    let f = fixture().await;
    let (creation, child) = launched(&f).await;
    creation.initialize("child1", &child).await.unwrap();
    let settings = async || {
        let view = f.service.effective("child1").await.unwrap();
        view.settings().unwrap().clone()
    };
    let before = settings().await;
    let mutation = json!({"expectedRevision": 0, "expectedDigest": "missing",
        "changes": {"model": {"provider": "x", "modelId": "low"},
            "permissionRuleSetId": "autonomous"},
        "resets": []});
    f.service.save(&Target::User, &mutation).await.unwrap();
    assert_eq!(settings().await, before);
}

#[tokio::test]
async fn a_required_child_model_supplies_a_missing_one() {
    let f = fixture().await;
    let low = json!({"provider": "x", "modelId": "low"});
    let worker = json!({"schemaVersion": 1, "name": "worker", "whenToUse": "Work",
        "usableBy": "subagent", "instructions": "Do work", "requirements": {"model": low}});
    f.service
        .save_profile(&Target::User, "worker", "missing", worker)
        .await
        .unwrap();
    let creation = Creation::new(f.service.clone(), None, Arc::new(AnyRules));
    let lead = CreationRequest {
        project_id: "p".into(),
        overrides: json!({"model": {"provider": "x", "modelId": "m"},
            "tools": {"subagents": {"enabled": true}},
            "subagents": {"worker": {"enabled": true}}}),
        ..CreationRequest::default()
    };
    creation.initialize("c1", &lead).await.unwrap();
    let application = creation.resolve_profile("c1", "worker").await.unwrap();
    let child = CreationRequest {
        project_id: "p".into(),
        parent_id: Some("c1".into()),
        application: Some(application),
        ..CreationRequest::default()
    };
    creation.initialize("child1", &child).await.unwrap();
    let effective = f.service.effective("child1").await.unwrap();
    assert_eq!(effective.settings().unwrap()["model"], low);
    let document = effective.conversation_document().unwrap();
    assert!(document.document["frozenDefaults"]["model"].is_null());
}

#[tokio::test]
async fn untrusted_and_malformed_definitions_shadow_and_cannot_be_launched() {
    let f = fixture().await;
    let coding = json!({"schemaVersion": 1, "name": "coding", "whenToUse": "Coding",
        "usableBy": "both", "instructions": "Project"});
    crate::agent::testing::put(
        &f.project.join(".nerve/agent-profiles/coding.json"),
        &coding,
    );
    let user = f.service.files().paths.profile_dir(None);
    crate::agent::testing::put(&user.join("broken.json"), &json!("{"));
    let creation = Creation::new(f.service.clone(), None, Arc::new(AnyRules));
    // Created directly: the lead's own default profile is the shadowed one.
    let document = json!({"schemaVersion": 1, "revision": 1, "appliedProfile": null,
        "overrides": {"model": {"provider": "x", "modelId": "m"},
            "tools": {"subagents": {"enabled": true}},
            "subagents": {"coding": {"enabled": true}, "broken": {"enabled": true},
                "missing": {"enabled": true}}}});
    f.service
        .create_conversation("c1", &document, Fence::new())
        .await
        .unwrap();
    for profile in ["coding", "broken", "missing"] {
        assert!(
            creation.resolve_profile("c1", profile).await.is_err(),
            "{profile}"
        );
    }
}

#[tokio::test]
async fn a_forks_documents_are_byte_identical_and_resolve_like_the_source() {
    let f = fixture().await;
    let creation = Creation::new(f.service.clone(), None, Arc::new(AnyRules));
    creation.initialize("c1", &request(None)).await.unwrap();
    creation.copy_documents("c1", "c2").await.unwrap();
    let read = |id: &str| std::fs::read(f.agent_path(id)).unwrap();
    assert_eq!(read("c1"), read("c2"));
    let settings = async |id: &str| {
        let view = f.service.effective(id).await.unwrap();
        view.settings().unwrap().clone()
    };
    assert_eq!(settings("c2").await, settings("c1").await);
    assert!(creation.copy_documents("missing", "c3").await.is_err());
}
