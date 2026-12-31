use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::agent::documents::Target;
use crate::permissions::tests::{source_of, started};

fn find<'a>(resources: &'a [Value], kind: &str, id: &str) -> &'a Value {
    resources
        .iter()
        .find(|resource| resource["kind"] == kind && resource["id"] == id)
        .unwrap_or_else(|| panic!("{kind} {id} in {resources:?}"))
}

#[tokio::test]
async fn states_follow_the_files_and_a_broken_edit_keeps_the_loaded_version() {
    let (f, permissions) = started().await;
    let files = f.service.files().clone();
    let skill = f.project.join(".agents/skills/tidy");
    std::fs::create_dir_all(&skill).unwrap();
    let text = "---\nname: tidy\ndescription: Tidy up.\n---\nBody\n";
    std::fs::write(skill.join("SKILL.md"), text).unwrap();

    let mut registry = ResourceRegistry::default();
    registry.register(Box::new(PermissionResources(permissions.clone())));
    registry.register(Box::new(AgentResources {
        service: f.service.clone(),
        permissions: permissions.clone(),
    }));
    registry.register(Box::new(SkillResources {
        home: files.paths.home.clone(),
        user_home: files.paths.user_home.clone(),
        builtin: Arc::new(|| Box::pin(async { Vec::new() })),
        trust: files.trust.clone(),
    }));
    let registry = Arc::new(registry);
    let tools = ConfigurationTools {
        home: files.paths.home.clone(),
        agents: f.service.clone(),
        permissions,
        registry: registry.clone(),
        tools: Arc::new(crate::permissions::tests::Fakes),
        models: Arc::new(Vec::new),
    };
    let view = ViewContext {
        conversation_id: "c1".into(),
        project_id: "p".into(),
        project_dir: f.project.clone(),
        cwd: f.project.to_string_lossy().into_owned(),
    };
    let described = tools.describe(&view).await.unwrap();
    assert_eq!(described["ruleSet"]["id"], "autonomous", "{described}");
    let explained = tools.explain(&view, "write", json!({})).await.unwrap();
    assert_eq!(explained["decision"], "allow", "{explained}");
    assert!(tools.explain(&view, "Write", json!({})).await.is_err());
    let listed = tools
        .list(&view, &json!({"kind": "skill", "scope": "project"}))
        .await;
    assert_eq!(listed["resources"].as_array().unwrap().len(), 1);
    let project = ResourceContext {
        project_scope: true,
        project_id: Some("p".into()),
        project_directory: Some(f.project.clone()),
        conversation_id: None,
    };
    let listed = registry.list(&project).await;
    let waiting = find(&listed, "skill", "tidy");
    assert_eq!(waiting["state"], "needs_review", "{waiting}");

    let user = ResourceContext::default();
    f.service.ensure_loaded(&Target::User).await.unwrap();
    let path = files.paths.user_config_dir().join("agent.json");
    let valid = r#"{"schemaVersion":1,"revision":1,"overrides":{}}"#;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, valid).unwrap();
    registry.reload(&user).await;
    std::fs::write(
        &path,
        r#"{"schemaVersion":1,"revision":2,"overrides":{"permissionRuleSetId":"nope"}}"#,
    )
    .unwrap();
    let checked = registry.check(&user).await;
    let broken = find(&checked, "agent-preferences", "agent.json");
    assert_eq!(broken["state"], "invalid", "{broken}");
    let reloaded = registry.reload(&user).await;
    let kept = find(&reloaded, "agent-preferences", "agent.json");
    assert_eq!(kept["previousVersionActive"], true, "{kept}");
    assert_eq!(kept["state"], "active");
    let listed = registry.list(&user).await;
    assert!(
        listed.iter().all(|entry| entry["id"] != "(unavailable)"),
        "{listed:?}"
    );
}

use std::path::{Path, PathBuf};

use nerve_contracts::TrustedResourceKind as Kind;

use crate::agent::testing::{Fixture, fixture, put};

struct Port {
    f: Fixture,
    registry: ResourceRegistry,
    home: PathBuf,
}

async fn port() -> Port {
    // No conversation: nothing has listed the profile folders yet.
    let f = fixture().await;
    let permissions = source_of(&f);
    let files = f.service.files().clone();
    let mut registry = ResourceRegistry::default();
    registry.register(Box::new(PermissionResources(permissions.clone())));
    registry.register(Box::new(AgentResources {
        service: f.service.clone(),
        permissions,
    }));
    registry.register(Box::new(SkillResources {
        home: files.paths.home.clone(),
        user_home: files.paths.user_home.clone(),
        builtin: Arc::new(|| Box::pin(async { Vec::new() })),
        trust: files.trust.clone(),
    }));
    Port {
        home: files.paths.home.clone(),
        f,
        registry,
    }
}

impl Port {
    fn project_context(&self, project_scope: bool) -> ResourceContext {
        ResourceContext {
            project_scope,
            project_id: Some("p".into()),
            project_directory: Some(self.f.project.clone()),
            conversation_id: None,
        }
    }

    async fn check(&self) -> Vec<Value> {
        self.registry.check(&ResourceContext::default()).await
    }

    async fn reload(&self) -> Vec<Value> {
        self.registry.reload(&ResourceContext::default()).await
    }

    fn profile(&self, name: &str) -> PathBuf {
        self.home
            .join("agent")
            .join("agent-profiles")
            .join(format!("{name}.json"))
    }

    /// Writes a user file as one the user has approved.
    async fn trusted(&self, kind: Kind, path: &Path, value: &Value) {
        put(path, value);
        let kind = serde_json::to_value(kind).unwrap();
        let decision = crate::schema::decode(&json!({
            "kind": kind, "projectId": null, "resourceKey": path.to_string_lossy(),
            "name": null, "status": "trusted",
            "contentDigest": crate::trust::bytes_digest(&std::fs::read(path).unwrap()),
        }))
        .unwrap();
        self.f
            .service
            .files()
            .trust
            .decide(decision, None)
            .await
            .unwrap();
    }
}

fn kind_of(path: &Path) -> Kind {
    let name = path.file_name().unwrap().to_string_lossy();
    match path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .as_ref()
    {
        "agent-profiles" => Kind::AgentProfile,
        "rule-sets" => Kind::PermissionRuleSet,
        _ if name == "permissions.json" => Kind::Permissions,
        _ => Kind::Capabilities,
    }
}

impl Port {
    /// The reference fixtures treat every user file as approved, whatever it holds.
    async fn user(&self, path: &Path, value: &Value) {
        self.trusted(kind_of(path), path, value).await;
    }
}

fn valid_profile(name: &str, usable_by: &str) -> Value {
    json!({"schemaVersion": 1, "name": name, "whenToUse": "Review a finished change.",
        "usableBy": usable_by, "instructions": ""})
}

/// `(kind, id, state)` of each resource.
fn shapes(resources: &[Value]) -> Vec<(&str, &str, &str)> {
    resources
        .iter()
        .map(|resource| {
            (
                resource["kind"].as_str().unwrap(),
                resource["id"].as_str().unwrap(),
                resource["state"].as_str().unwrap(),
            )
        })
        .collect()
}

fn codes(resource: &Value) -> Vec<String> {
    resource["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            format!(
                "{}:{}",
                entry["level"].as_str().unwrap(),
                entry["code"].as_str().unwrap()
            )
        })
        .collect()
}

#[tokio::test]
async fn check_activates_nothing_and_reload_shows_new_and_deleted_profiles() {
    let port = port().await;
    assert_eq!(port.reload().await, Vec::<Value>::new());
    let file = port.profile("reviewer");
    port.user(&file, &json!("{ not json")).await;
    let checked = port.check().await;
    assert_eq!(shapes(&checked), [("agent-profile", "reviewer", "invalid")]);
    assert_eq!(checked[0]["path"], file.to_string_lossy().as_ref());
    assert_eq!(checked[0]["diagnostics"][0]["code"], "malformed-json");
    assert_eq!(port.reload().await, checked);

    port.trusted(
        Kind::AgentProfile,
        &file,
        &valid_profile("reviewer", "lead"),
    )
    .await;
    assert_eq!(port.reload().await, Vec::<Value>::new());
    let profiles = port.f.service.profiles();
    let lookup = profiles.get("reviewer", None, false).await.unwrap();
    assert!(matches!(
        lookup,
        crate::agent::profiles::Lookup::Available { .. }
    ));
    std::fs::remove_file(&file).unwrap();
    assert_eq!(port.reload().await, Vec::<Value>::new());
    let lookup = profiles.get("reviewer", None, false).await.unwrap();
    assert!(!matches!(
        lookup,
        crate::agent::profiles::Lookup::Available { .. }
    ));
}

#[tokio::test]
async fn a_sub_agent_setting_naming_a_missing_profile_is_reported() {
    let port = port().await;
    let worker = valid_profile("worker", "subagent");
    port.trusted(Kind::AgentProfile, &port.profile("worker"), &worker)
        .await;
    let agent = json!({"schemaVersion": 1, "revision": 1, "overrides": {
        "subagents": {"worker": {"enabled": true}, "gone": {"enabled": true}}
    }});
    port.trusted(
        Kind::Capabilities,
        &port.home.join("config/agent.json"),
        &agent,
    )
    .await;
    let resources = port.reload().await;
    assert_eq!(resources.len(), 1, "{resources:?}");
    assert_eq!(resources[0]["kind"], "agent-preferences");
    assert_eq!(codes(&resources[0]), ["warning:missing-profile"]);
    assert_eq!(
        resources[0]["diagnostics"][0]["pointer"],
        "/overrides/subagents/gone"
    );
}

#[tokio::test]
async fn invalid_permission_files_and_rule_sets_are_reported() {
    let port = port().await;
    port.user(
        &port.home.join("config/permissions.json"),
        &json!({"schemaVersion": 2, "overlays": "nope"}),
    )
    .await;
    port.user(&port.home.join("config/rule-sets/mine.json"), &json!({}))
        .await;
    let resources = port.reload().await;
    assert_eq!(
        shapes(&resources),
        [
            ("permission-overlay", "permissions.json", "invalid"),
            ("rule-set", "mine", "invalid"),
        ]
    );
    assert_eq!(resources[0]["diagnostics"][0]["pointer"], "/overlays");
}

#[tokio::test]
async fn an_invalid_edit_of_loaded_files_keeps_the_previous_versions() {
    let port = port().await;
    let overlay = port.home.join("config/permissions.json");
    let empty = json!({"schemaVersion": 2, "overlays": []});
    port.trusted(Kind::Permissions, &overlay, &empty).await;
    let profile = port.profile("reviewer");
    let reviewer = valid_profile("reviewer", "lead");
    port.trusted(Kind::AgentProfile, &profile, &reviewer).await;
    assert_eq!(port.reload().await, Vec::<Value>::new());
    for path in [&overlay, &profile, &port.home.join("config/agent.json")] {
        port.user(path, &json!("{ not json")).await;
    }
    let resources = port.reload().await;
    let mut kinds: Vec<&str> = shapes(&resources).iter().map(|(kind, ..)| *kind).collect();
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        ["agent-preferences", "agent-profile", "permission-overlay"]
    );
    for resource in &resources {
        assert_eq!(resource["state"], "active", "{resource}");
        assert_eq!(resource["previousVersionActive"], true, "{resource}");
        assert_eq!(resource["diagnostics"][0]["level"], "error");
    }
    let health = port.f.service.ensure_loaded(&Target::User).await.unwrap();
    assert_ne!(health.status(), "unavailable");
}

#[tokio::test]
async fn warnings_report_mistakes_that_load_and_a_missing_selection_is_not_activated() {
    let port = port().await;
    let rule = |id: &str, priority: u64, name: &str| {
        json!({"id": id, "enabled": true, "priority": priority, "enforcement": "overridable",
            "when": {"toolNames": [name]}, "decision": "allow"})
    };
    let mine = json!({"schemaVersion": 1, "id": "other", "name": "Mine", "source": "user",
        "enabled": true, "rules": [rule("shell", 1, "Bash"), rule("any-shell", 2, "bash")]});
    let path = port.home.join("config/rule-sets/mine.json");
    port.trusted(Kind::PermissionRuleSet, &path, &mine).await;
    let overlay = json!({"schemaVersion": 2,
        "overlays": [{"ruleSetId": "nope", "rules": []}]});
    let path = port.home.join("config/permissions.json");
    port.trusted(Kind::Permissions, &path, &overlay).await;
    let resources = port.reload().await;
    assert_eq!(
        shapes(&resources)
            .iter()
            .map(|(kind, _, state)| (*kind, *state))
            .collect::<Vec<_>>(),
        [("permission-overlay", "active"), ("rule-set", "active")]
    );
    assert_eq!(codes(&resources[0]), ["warning:unknown-rule-set"]);
    assert_eq!(
        codes(&resources[1]),
        [
            "warning:rule-set-id-mismatch",
            "warning:unknown-tool-name",
            "warning:unbounded-allow"
        ]
    );
    let message = resources[1]["diagnostics"][1]["message"].as_str().unwrap();
    assert!(message.contains("Use \"bash\""), "{message}");

    // Selecting a rule set that does not exist would block every tool call.
    let agent = json!({"schemaVersion": 1, "revision": 1,
        "overrides": {"permissionRuleSetId": "missing"}});
    let path = port.home.join("config/agent.json");
    port.f.service.ensure_loaded(&Target::User).await.unwrap();
    port.trusted(Kind::Capabilities, &path, &agent).await;
    let preferences =
        |resources: &[Value]| find(resources, "agent-preferences", "agent.json").clone();
    let checked = preferences(&port.check().await);
    assert_eq!(checked["state"], "invalid");
    assert_eq!(
        checked["diagnostics"][0]["pointer"],
        "/overrides/permissionRuleSetId"
    );
    let reloaded = preferences(&port.reload().await);
    assert_eq!(reloaded["previousVersionActive"], true, "{reloaded}");
    let health = port.f.service.ensure_loaded(&Target::User).await.unwrap();
    let document = &health.loaded().unwrap().document;
    assert!(document["overrides"]["permissionRuleSetId"].is_null());
}

#[tokio::test]
async fn a_project_reload_flags_an_unapproved_overlay_and_never_trusts_it() {
    let port = port().await;
    let file = port.f.project.join(".nerve/config/permissions.json");
    put(
        &file,
        &json!({"version": 4, "schemaVersion": 2, "overlays": []}),
    );
    let context = port.project_context(true);
    for _ in 0..2 {
        let resources = port.registry.reload(&context).await;
        assert_eq!(
            shapes(&resources),
            [("permission-overlay", "permissions.json", "needs_review")]
        );
        assert_eq!(resources[0]["approval"]["kind"], "trust");
        assert_eq!(codes(&resources[0]), ["warning:needs-review"]);
    }
}

#[tokio::test]
async fn valid_profiles_report_nothing_and_an_invalid_field_is_explained() {
    let port = port().await;
    for (name, usable_by) in [("lead-only", "lead"), ("helper", "subagent")] {
        let value = valid_profile(name, usable_by);
        port.trusted(Kind::AgentProfile, &port.profile(name), &value)
            .await;
    }
    assert_eq!(port.reload().await, Vec::<Value>::new());
    port.user(
        &port.profile("reviewer"),
        &valid_profile("reviewer", "teammate"),
    )
    .await;
    let resources = port.reload().await;
    assert_eq!(resources.len(), 1, "{resources:?}");
    let diagnostic = &resources[0]["diagnostics"][0];
    assert_eq!(diagnostic["level"], "error");
    assert_eq!(diagnostic["pointer"], "/usableBy");
    let message = diagnostic["message"].as_str().unwrap();
    assert!(message.starts_with("Invalid value. "), "{message}");
    assert!(message.contains(" Detail: Invalid option"), "{message}");
}

#[tokio::test]
async fn a_profile_naming_a_missing_rule_set_loads_with_a_warning() {
    let port = port().await;
    let mut careful = valid_profile("careful", "lead");
    careful["requirements"] = json!({"permissionRuleSetId": "no-such-set"});
    port.trusted(Kind::AgentProfile, &port.profile("careful"), &careful)
        .await;
    for resources in [port.check().await, port.reload().await] {
        assert_eq!(resources.len(), 1, "{resources:?}");
        assert_eq!(resources[0]["state"], "active");
        assert_eq!(codes(&resources[0]), ["warning:unknown-rule-set"]);
        assert_eq!(
            resources[0]["diagnostics"][0]["pointer"],
            "/requirements/permissionRuleSetId"
        );
    }
}

#[tokio::test]
async fn list_shows_every_resource_after_precedence() {
    let port = port().await;
    let skill = "---\nname: review\ndescription: review guidance\n---\nBody\n";
    for root in [
        port.home.join("agent/skills"),
        port.f.project.join(".nerve/skills"),
    ] {
        put(&root.join("review/SKILL.md"), &json!(skill));
    }
    let reviewer = valid_profile("reviewer", "lead");
    port.trusted(Kind::AgentProfile, &port.profile("reviewer"), &reviewer)
        .await;
    let user = port.registry.list(&port.project_context(false)).await;
    assert!(user.iter().any(|resource| {
        resource["kind"] == "rule-set"
            && resource["scope"] == "builtin"
            && resource["state"] == "active"
    }));
    let listed = find(&user, "agent-profile", "reviewer");
    assert_eq!(
        (&listed["scope"], &listed["state"]),
        (&json!("user"), &json!("active"))
    );
    let shadowed: Vec<&Value> = user
        .iter()
        .filter(|resource| resource["kind"] == "skill" && resource["id"] == "review")
        .collect();
    assert_eq!(shadowed.len(), 1, "{user:?}");
    assert_eq!(shadowed[0]["scope"], "user");
    assert_eq!(shadowed[0]["state"], "shadowed");
    assert_eq!(shadowed[0]["shadowedBy"], "project");
    let in_project = port.registry.list(&port.project_context(true)).await;
    assert_eq!(shapes(&in_project), [("skill", "review", "needs_review")]);
}
