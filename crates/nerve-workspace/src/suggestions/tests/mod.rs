mod builtins;
mod enablement;

use std::sync::Mutex;

use nerve_contracts::{PromptSuggestionSourceKind, TrustState};

use super::document::sha256;
use super::types::{Definition, GitContext, Situation};
use super::*;

struct Facts {
    directory: String,
    repo: Mutex<Value>,
}

#[async_trait]
impl SuggestionFacts for Facts {
    fn project(&self, project_id: &str) -> Result<SuggestionProject, ServiceError> {
        Ok(SuggestionProject {
            id: project_id.to_owned(),
            name: "project".to_owned(),
            dir: self.directory.clone(),
        })
    }
    fn projects(&self) -> Vec<SuggestionProject> {
        self.project("proj_a").into_iter().collect()
    }
    async fn conversation(
        &self,
        _project_id: &str,
        conversation_id: &str,
    ) -> Result<SuggestionConversation, ServiceError> {
        Ok(SuggestionConversation {
            id: conversation_id.to_owned(),
            title: "t".to_owned(),
            permission_rule_set_id: "default".to_owned(),
            reasoning_level: "low".to_owned(),
            status: "failed".to_owned(),
        })
    }
    async fn repositories(&self, _project_id: &str) -> Option<Discovery> {
        let repo = self.repo.lock().expect("repo").clone();
        Some(Discovery {
            project_is_repo: true,
            repos: vec![serde_json::from_value(repo).expect("repo")],
        })
    }
    async fn github_status(&self, _project_id: &str, _repo: &str) -> Option<Github> {
        Some(Github {
            available: true,
            authenticated: true,
        })
    }
    fn open_pull_request(
        &self,
        _project_id: &str,
        _repo: &str,
        _branch: &str,
    ) -> Option<Option<SuggestionPullRequest>> {
        Some(None)
    }
}

struct Silent;

impl Notices for Silent {
    fn publish(&self, _kind: &str, _data: Value) {}
    fn publish_ephemeral(&self, _kind: &str, _data: Value) {}
}

struct Context {
    suggestions: PromptSuggestions,
    facts: Arc<Facts>,
    dir: tempfile::TempDir,
}

async fn setup() -> Context {
    let dir = tempfile::tempdir().expect("temp dir");
    let db = nerve_storage::db::Db::open(dir.path().join("db.sqlite"), Arc::new(|_| {}))
        .expect("database");
    db.call(|session| {
        session
            .conn()
            .execute(
                "INSERT INTO project VALUES ('proj_a', 'a', '/tmp', '2026-01-01', '2026-01-01')",
                [],
            )
            .expect("project");
        Ok::<_, nerve_storage::db::DbError>(())
    })
    .await
    .expect("project");
    let trust = TrustStore::load(db).await.expect("trust");
    let facts = Arc::new(Facts {
        // The real path, as an opened project has: the temporary folder can be a link or,
        // on Windows, a short name.
        directory: nerve_compat::path::realpath(dir.path())
            .expect("real path")
            .join("work")
            .to_string_lossy()
            .into_owned(),
        repo: Mutex::new(json!({
            "relativePath": ".", "absDir": "/w", "name": "project", "worktreeGroup": "/w/.git",
            "primaryWorktree": true, "isRepo": true, "currentBranch": "feature/x",
            "detached": false, "ahead": 1, "behind": 0, "hasUpstream": true,
            "unpublishedCount": null, "stashCount": 0, "hasRemote": true,
            "hasGithubRemote": true, "baseBranch": "main", "onBaseBranch": false,
            "mergedToBase": false, "dirty": true, "changeCount": 2,
        })),
    });
    let suggestions = PromptSuggestions::new(SuggestionDependencies {
        user_directory: dir.path().join("agent/suggestions"),
        config_directory: dir.path().join("config"),
        facts: facts.clone(),
        projects: ProjectMigration::new(dir.path(), Some(trust.clone())),
        trust,
        notices: Arc::new(Silent),
    });
    Context {
        suggestions,
        facts,
        dir,
    }
}

fn file(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    std::fs::write(path, text).expect("file");
}

fn names(result: &PromptSuggestionListForProjectResult) -> Vec<&str> {
    result.suggestions.iter().map(|s| s.name.as_str()).collect()
}

#[tokio::test]
async fn built_ins_follow_the_repository_state() {
    let context = setup().await;
    let result = context
        .suggestions
        .list_for_project("proj_a", None)
        .await
        .expect("list");
    assert_eq!(names(&result), ["commit-changes", "create-pull-request"]);
    let commit = &result.suggestions[0];
    assert_eq!(commit.label, "Commit 2 changes");
    assert_eq!(commit.prompt, "Commit the changes locally.");
    assert_eq!(
        commit.context.as_deref(),
        Some("feature/x (base main) · 2 uncommitted changes")
    );
    let cleanup = result
        .statuses
        .iter()
        .find(|s| s.name == "cleanup-merged-branch")
        .expect("status");
    assert_eq!(
        cleanup.prompt_preview.as_deref(),
        Some("Delete the merged branch `feature/example` and switch to an up-to-date `main`.")
    );

    context.facts.repo.lock().expect("repo")["relativePath"] = json!("sub");
    let result = context
        .suggestions
        .list_for_project("proj_a", Some("conv_1"))
        .await
        .expect("list");
    assert_eq!(
        result.suggestions[0].prompt,
        "Commit the changes locally. Do this in `sub`."
    );
}

#[tokio::test]
async fn files_need_trust_and_choices_decide_what_shows() {
    let context = setup().await;
    let suggestions = &context.suggestions;
    let user = context.dir.path().join("agent/suggestions");
    file(
        user.join("commit-changes.md"),
        "---\nlabel: Mine\norder: 1\n---\nDo it my way.\n",
    );
    file(user.join("bad.md"), "---\nwhen: { nope: true }\n---\nx\n");
    let result = suggestions
        .list_for_project("proj_a", None)
        .await
        .expect("list");
    // Waiting for review never hides the built-in of the same name.
    assert_eq!(names(&result)[0], "commit-changes");
    let mine = result
        .statuses
        .iter()
        .find(|s| s.definition_key == "user:commit-changes")
        .expect("status");
    assert_eq!(mine.status.as_str(), "needs_review");
    assert_eq!(result.diagnostics.as_ref().map(Vec::len), Some(1));

    let created = suggestions
        .create(
            serde_json::from_value(json!({
                "scope": "user", "name": "say-hi", "label": "Say: hi", "prompt": "Hi.",
            }))
            .expect("request"),
        )
        .await
        .expect("created");
    assert_eq!(created.status.as_str(), "trusted");
    assert_eq!(created.label, "Say: hi");
    let update: PromptSuggestionEnabledUpdateParams =
        serde_json::from_value(json!({ "definitionKey": "user:say-hi", "enabled": false }))
            .expect("request");
    suggestions.update_enabled(update).await.expect("update");
    let result = suggestions
        .list_for_project("proj_a", None)
        .await
        .expect("list");
    assert!(!names(&result).contains(&"say-hi"));
}

#[tokio::test]
async fn project_files_and_choices_are_trusted_and_predicates_run() {
    let context = setup().await;
    let suggestions = &context.suggestions;
    let request: PromptSuggestionCreateParams = serde_json::from_value(json!({
        "scope": "project", "projectId": "proj_a", "name": "hello", "label": "Hello",
        "prompt": "Hello.",
    }))
    .expect("request");
    let created = suggestions.create(request.clone()).await.expect("created");
    assert_eq!(created.status.as_str(), "trusted");
    assert!(suggestions.create(request).await.is_err());

    let work = context.dir.path().join("work/.nerve/suggestions");
    file(
        work.join("js.md"),
        "---\nenable:\n  js: |\n    function enable(c) { return c.git.repos.length === 1; }\n---\nRun.\n",
    );
    let result = suggestions
        .list_for_project("proj_a", None)
        .await
        .expect("list");
    assert_eq!(result.trust_requests.len(), 1);
    let migrated = std::fs::read_to_string(work.join("js.md")).expect("file");
    assert!(migrated.contains("enable-js") && migrated.contains("schemaVersion: 2"));

    // The configuration review names the script and the bytes a decision trusts.
    let target = nerve_config::review::ReviewTarget {
        kind: "prompt-suggestion".into(),
        id: "js".into(),
        project_id: Some("proj_a".into()),
    };
    let review = suggestions.review(&target).await.expect("review");
    assert_eq!(review.lines[0].short, "Runs a script");
    assert_eq!(review.lines[2].text, "Always appears in this project");
    assert_eq!(review.digest, sha256(migrated.as_bytes()));

    let update: PromptSuggestionEnabledUpdateParams = serde_json::from_value(json!({
        "definitionKey": "project:proj_a:hello", "enabled": false,
        "scope": "project", "projectId": "proj_a",
    }))
    .expect("request");
    suggestions.update_enabled(update).await.expect("update");
    let choices = suggestions.project_file("proj_a").await.expect("file");
    assert_eq!(choices.status.as_str(), "trusted");
    let result = suggestions
        .list_for_project("proj_a", None)
        .await
        .expect("list");
    assert!(!names(&result).contains(&"hello"));
}

fn definition(script: Option<&str>) -> Definition {
    Definition {
        id: "suggestion".to_owned(),
        definition_key: "user:test".to_owned(),
        name: "test".to_owned(),
        label: "Test".to_owned(),
        description: None,
        prompt: "Do something".to_owned(),
        order: 1.0,
        default_enabled: true,
        enabled: true,
        user_enabled: None,
        project_enabled: None,
        when: serde_json::from_value(json!({
            "hasRepos": false, "permissionRuleSets": ["read_only"],
        }))
        .expect("when"),
        enable_js: script.map(str::to_owned),
        predicate_hash: Some("digest".to_owned()),
        trust_id: Some("trust".to_owned()),
        kind: PromptSuggestionSourceKind::User,
        path: "/suggestions/test.md".to_owned(),
        project_id: None,
        builtin: None,
    }
}

#[test]
fn conditions_and_predicates_fail_closed() {
    let situation = |rule_set: &str| Situation {
        project: SuggestionProject {
            id: "proj_test".to_owned(),
            name: "Test".to_owned(),
            dir: "/project".to_owned(),
        },
        conversation: Some(SuggestionConversation {
            id: "conv_test".to_owned(),
            title: "Test".to_owned(),
            permission_rule_set_id: rule_set.to_owned(),
            reasoning_level: "medium".to_owned(),
            status: "idle".to_owned(),
        }),
        git: GitContext {
            project_is_repo: false,
            github: None,
            repos: Vec::new(),
        },
    };
    let script = "function enable(c) { return c.conversation.reasoningLevel === 'medium' && !('agent' in c); }";
    let run = |definition: Definition, rule_set: &str, state: TrustState| {
        evaluator::evaluate(&situation(rule_set), &[definition], &|_| state)
    };
    let waiting = run(
        definition(Some(script)),
        "read_only",
        TrustState::NeedsReview,
    );
    assert_eq!(
        (waiting.suggestions.len(), waiting.trust_requests.len()),
        (0, 1)
    );
    // A decline asks nothing and runs nothing.
    let declined = run(definition(None), "read_only", TrustState::Declined);
    assert_eq!(
        (declined.suggestions.len(), declined.trust_requests.len()),
        (0, 0)
    );
    let trusted = run(definition(Some(script)), "read_only", TrustState::Trusted);
    assert_eq!(trusted.suggestions.len(), 1);
    let other = run(definition(Some(script)), "full_access", TrustState::Trusted);
    assert!(other.suggestions.is_empty());
    for code in [
        "function enable() { return 'true'; }",
        "function enable() { throw new Error('no'); }",
        "function enable() { while (true) {} }",
    ] {
        let result = run(definition(Some(code)), "read_only", TrustState::Trusted);
        assert!(result.suggestions.is_empty(), "{code}");
    }
    let mut builtin = definition(None);
    builtin.kind = PromptSuggestionSourceKind::Builtin;
    let shipped = run(builtin, "read_only", TrustState::NeedsReview);
    assert_eq!(shipped.suggestions.len(), 1);
}
