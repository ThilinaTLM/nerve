use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::agent::documents::Target;
use crate::permissions::tests::started;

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
        builtin: Arc::new(Vec::new),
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
