use nerve_contracts::{
    AvailableSkill, CompletionSearchResult, CompletionSelectParams, CompletionSelectParamsAction,
    CompletionSourceStateStatus as Status, GithubIssue, GithubPr, LaunchDefinitionCatalog,
    LaunchRecord,
};

use super::*;

/// Canned answers of the other areas, and the settings the toggles write.
#[derive(Default)]
struct World {
    saved: Mutex<Vec<Value>>,
    child: Mutex<bool>,
}

#[async_trait]
impl CompletionSources for World {
    async fn repositories(&self, _project_id: &str) -> Result<RepoDiscovery, ServiceError> {
        let repo = |path: &str| {
            json!({"relativePath": path, "absDir": path, "name": path, "worktreeGroup": path,
                "primaryWorktree": true, "isRepo": true, "currentBranch": "main",
                "detached": false, "ahead": 0, "behind": 0, "hasUpstream": true,
                "unpublishedCount": 0, "stashCount": 0, "hasRemote": true,
                "hasGithubRemote": true, "baseBranch": "main", "onBaseBranch": true,
                "mergedToBase": false, "dirty": false, "changeCount": 0})
        };
        let mut root = repo(".");
        root["name"] = json!("shop");
        root["hasGithubRemote"] = json!(false);
        let mut worktree = repo("my trees/fix-login");
        worktree["name"] = json!("shop");
        worktree["primaryWorktree"] = json!(false);
        worktree["hasGithubRemote"] = json!(false);
        worktree["currentBranch"] = json!("fix/login");
        serde_json::from_value(json!({
            "projectIsRepo": true, "repos": [repo("one"), repo("two"), root, worktree]
        }))
        .map_err(|error| ServiceError::internal(error.to_string()))
    }
    async fn open_pull_requests(
        &self,
        _project_id: &str,
        repository: &str,
    ) -> Result<RemoteRepo<GithubPr>, ServiceError> {
        if repository == "two" {
            return Ok(RemoteRepo {
                items: Vec::new(),
                fresh: false,
                unavailable: true,
                failure_code: Some("GH_API_UNAVAILABLE".to_owned()),
                refreshing: false,
                updated_at: None,
            });
        }
        let pr = serde_json::from_value(json!({
            "number": 7, "title": "Fix index", "url": "https://g/pr/7", "state": "OPEN",
            "isDraft": false, "headRefName": "fix", "baseRefName": "main",
            "updatedAt": "2026-01-01T00:00:00.000Z", "author": "me", "commentCount": 0,
            "checks": {"status": "none", "total": 0, "passed": 0, "failed": 0, "pending": 0,
                "runs": []}
        }))
        .map_err(|error| ServiceError::internal(error.to_string()))?;
        Ok(RemoteRepo {
            items: vec![pr],
            fresh: true,
            unavailable: false,
            failure_code: None,
            refreshing: false,
            updated_at: Some("2026-01-01T00:00:00.000Z".to_owned()),
        })
    }
    async fn issues(
        &self,
        _project_id: &str,
        _repository: &str,
    ) -> Result<RemoteRepo<GithubIssue>, ServiceError> {
        Err(ServiceError::internal("no"))
    }
    fn launches(&self) -> Vec<LaunchRecord> {
        Vec::new()
    }
    async fn launch_definitions(
        &self,
        _project_id: &str,
    ) -> Result<LaunchDefinitionCatalog, ServiceError> {
        Err(ServiceError::internal("no"))
    }
    async fn skills(&self, _scope: &CompletionScope) -> Result<Vec<AvailableSkill>, ServiceError> {
        let skill = |source: &str, path: &str| {
            json!({"name": "review", "description": "Review code", "filePath": path,
                "source": source})
        };
        serde_json::from_value(json!([
            skill("project", "/a"),
            skill("user", "/b"),
            skill("nerve", "/c")
        ]))
        .map_err(|error| ServiceError::internal(error.to_string()))
    }
    fn tools(&self) -> Vec<(String, String)> {
        vec![
            ("bash".to_owned(), "Run a command".to_owned()),
            ("subagent_prompt".to_owned(), "Delegate".to_owned()),
        ]
    }
    fn children(&self, _scope: &CompletionScope) -> Vec<ChildConversation> {
        ["running", "idle"]
            .map(|status| ChildConversation {
                id: format!("conv_{status}"),
                title: "Helper".to_owned(),
                project_id: "p".to_owned(),
                parent_conversation_id: Some("c".to_owned()),
                status: status.to_owned(),
                updated_at: String::new(),
            })
            .into()
    }
}

#[async_trait]
impl CompletionConfiguration for World {
    async fn settings(&self, _scope: &CompletionScope) -> Result<ScopeSettings, ServiceError> {
        let saved = self.saved.lock().unwrap();
        let subagents = saved
            .iter()
            .any(|change| change["tools"]["subagents"]["enabled"] == true);
        Ok(ScopeSettings {
            settings: json!({
                "skills": {"defaults": {"file": true, "nerve": false}},
                "tools": {"subagents": {"enabled": subagents}},
                "subagents": {},
            }),
            missing: Vec::new(),
            required: Vec::new(),
            writable: !*self.child.lock().unwrap(),
            digest: format!("d{}", saved.len()),
            revision: saved.len() as u64,
        })
    }
    async fn save(
        &self,
        _scope: &CompletionScope,
        _base: &ScopeSettings,
        changes: Value,
    ) -> Result<(), ServiceError> {
        self.saved.lock().unwrap().push(changes);
        Ok(())
    }
    async fn child_profiles(&self, _project_id: &str) -> Result<Vec<ProfileEntry>, ServiceError> {
        Ok(vec![
            ProfileEntry {
                name: "scout".to_owned(),
                definition: Some(json!({"label": "Scout", "whenToUse": "Explore"})),
                revision: json!("1"),
            },
            ProfileEntry {
                name: "blocked".to_owned(),
                definition: None,
                revision: json!("2"),
            },
        ])
    }
}

fn world() -> (Arc<World>, Fixture) {
    let world = Arc::new(World::default());
    let f = fixture(create_providers(world.clone(), world.clone()));
    (world, f)
}

fn find<'a>(
    result: &'a CompletionSearchResult,
    label: &str,
) -> &'a nerve_contracts::CompletionItem {
    result
        .items
        .iter()
        .find(|item| item.display_label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no {label} in {:?}", result.items))
}

#[tokio::test]
async fn agent_sources_show_eligibility_and_toggle_through_the_owner() {
    let (world, f) = world();
    let result = f.service.search(params("skill:", Some("c"))).await.unwrap();
    assert_eq!(result.items.len(), 2);
    let shadowed: Vec<_> = result
        .items
        .iter()
        .map(|item| (item.info.as_deref(), item.available, item.enabled))
        .collect();
    assert!(shadowed.contains(&(Some("project"), Some(true), Some(true))));
    assert!(shadowed.contains(&(Some("nerve"), Some(false), Some(false))));

    let agents = f.service.search(params("agent:", Some("c"))).await.unwrap();
    assert_eq!(find(&agents, "Scout").enabled, Some(false));
    assert_eq!(find(&agents, "blocked").available, Some(false));
    assert_eq!(find(&agents, "Helper").status.as_deref(), Some("running"));
    assert_eq!(agents.items.len(), 3);

    let tools = f.service.search(params("tool:", Some("c"))).await.unwrap();
    assert_eq!(find(&tools, "bash").can_disable, Some(false));
    let delegate = find(&tools, "subagent_prompt").clone();
    let request = CompletionSelectParams {
        project_id: "p".to_owned(),
        conversation_id: Some("c".to_owned()),
        document_id: delegate.document_id.unwrap(),
        expected_version: delegate.version.unwrap(),
        action: CompletionSelectParamsAction::Select,
    };
    let selected = f.service.select(request).await.unwrap();
    assert_eq!(selected.item.enabled, Some(true));
    assert_eq!(
        world.saved.lock().unwrap()[0],
        json!({"tools": {"subagents": {"enabled": true}}})
    );
}

#[tokio::test]
async fn children_get_no_preference_editing() {
    let (world, f) = world();
    *world.child.lock().unwrap() = true;
    let tools = f.service.search(params("tool:", Some("c"))).await.unwrap();
    let delegate = find(&tools, "subagent_prompt");
    assert_eq!(delegate.can_disable, Some(false));
    assert_eq!(delegate.available, Some(false));
}

#[tokio::test]
async fn remote_failures_keep_healthy_repositories_and_name_the_cause() {
    let (_world, f) = world();
    let mut result = f.service.search(params("pr:", None)).await.unwrap();
    for _ in 0..1000 {
        if !result.items.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        result = f.service.search(params("pr:", None)).await.unwrap();
    }
    let pr = find(&result, "#7 Fix index");
    assert_eq!(pr.detail.as_deref(), Some("fix · me · one"));
    assert_eq!(pr.status.as_deref(), Some("open"));
    let state = result
        .sources
        .iter()
        .find(|state| state.source == "pull_requests")
        .unwrap();
    assert_eq!(state.status, Status::Stale);
    assert_eq!(
        state.reason.as_deref(),
        Some("GitHub is unreachable — showing cached results.")
    );
}

#[tokio::test]
async fn repositories_and_worktrees_are_mentioned_by_path() {
    let (_world, f) = world();
    let mut result = f.service.search(params("repo:", None)).await.unwrap();
    for _ in 0..1000 {
        if !result.items.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        result = f.service.search(params("repo:", None)).await.unwrap();
    }
    assert_eq!(result.items.len(), 4);
    let shown = |label| {
        let item = find(&result, label);
        let applied = item.apply.as_deref().unwrap_or(&item.label);
        (applied, item.detail.as_deref().unwrap())
    };
    assert_eq!(shown("one"), ("@repo:one", "main"));
    assert_eq!(shown("shop"), ("@repo:./", "main"));
    assert_eq!(
        shown("fix-login"),
        ("\"@worktree:my trees/fix-login\"", "fix/login · shop")
    );
    let labels = |result: CompletionSearchResult| -> Vec<_> {
        let labels = result.items.into_iter().map(|item| item.display_label);
        labels.map(Option::unwrap).collect()
    };
    // The branch finds a worktree too; the narrower scope leaves repositories out.
    let branch = f.service.search(params("fix/lo", None)).await.unwrap();
    assert_eq!(labels(branch), ["fix-login"]);
    let worktrees = f.service.search(params("worktree:", None)).await.unwrap();
    assert_eq!(labels(worktrees), ["fix-login"]);
}

#[tokio::test]
async fn only_running_children_of_the_conversation_are_offered() {
    let (_world, f) = world();
    let agents = f.service.search(params("agent:", Some("c"))).await.unwrap();
    let states: Vec<_> = agents
        .items
        .iter()
        .filter_map(|item| item.status.as_deref())
        .collect();
    assert_eq!(states, ["running"]);
    let unscoped = f.service.search(params("agent:", None)).await.unwrap();
    assert!(unscoped.items.iter().all(|item| item.status.is_none()));
}
