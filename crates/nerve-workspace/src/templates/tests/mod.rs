use std::sync::Mutex;

use nerve_contracts::Project;
use serde_json::Value;

use super::*;

struct OneProject(String);

impl Projects for OneProject {
    fn get(&self, id: &str) -> Option<Project> {
        serde_json::from_value(json!({
            "id": id, "name": "a", "directory": self.0,
            "createdAt": "2026-01-01", "updatedAt": "2026-01-01",
        }))
        .ok()
    }
    fn list(&self) -> Vec<Project> {
        self.get("proj_a").into_iter().collect()
    }
}

#[derive(Default)]
struct Recorded(Mutex<Vec<Value>>);

impl Notices for Recorded {
    fn publish(&self, kind: &str, data: Value) {
        assert_eq!(kind, "promptTemplates.changed");
        self.0.lock().expect("notices").push(data);
    }
    fn publish_ephemeral(&self, kind: &str, data: Value) {
        self.publish(kind, data);
    }
}

struct Context {
    templates: PromptTemplates,
    notices: Arc<Recorded>,
    dir: tempfile::TempDir,
}

async fn setup() -> Context {
    let dir = tempfile::tempdir().expect("temp dir");
    let db = nerve_storage::db::Db::open(dir.path().join("db.sqlite"), Arc::new(|_| {}))
        .expect("database");
    db.call(|session| {
        session.conn().execute(
            "INSERT INTO project VALUES ('proj_a', 'a', '/tmp', '2026-01-01', '2026-01-01')",
            [],
        )?;
        Ok::<_, nerve_storage::db::DbError>(())
    })
    .await
    .expect("project");
    let notices = Arc::new(Recorded::default());
    let work = dir.path().join("work").to_string_lossy().into_owned();
    let templates = PromptTemplates::new(TemplateDependencies {
        user_directory: dir.path().join("agent/templates"),
        projects: Arc::new(OneProject(work)),
        trust: TrustStore::load(db).await.expect("trust"),
        notices: notices.clone(),
    });
    Context {
        templates,
        notices,
        dir,
    }
}

impl Context {
    fn write(&self, path: &str, text: &str) {
        let path = self.dir.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        std::fs::write(path, text).expect("file");
    }

    fn exists(&self, path: &str) -> bool {
        self.dir.path().join(path).exists()
    }

    /// Source, state and whether it is overridden, of each template called `name`.
    async fn found(&self, name: &str) -> Vec<(String, String, bool)> {
        let listed = self.templates.list(Some("proj_a")).await.expect("list");
        let named = listed.templates.into_iter().filter(|t| t.name == name);
        named
            .map(|t| (t.source.to_string(), t.state.to_string(), t.overridden))
            .collect()
    }

    async fn save(&self, request: Value) -> Result<(), ServiceError> {
        let mut request = request;
        request["projectId"] = "proj_a".into();
        let request = serde_json::from_value(request).expect("a request");
        self.templates.save(request).await
    }
}

fn row(source: &str, state: &str, overridden: bool) -> (String, String, bool) {
    (source.into(), state.into(), overridden)
}

#[tokio::test]
async fn an_unapproved_project_template_replaces_nothing_until_it_is_approved() {
    let context = setup().await;
    context.write("work/.nerve/templates/pr.md", "Ours\n");
    context.write("agent/templates/pr.md", "Mine\n");
    assert_eq!(
        context.found("pr").await,
        [
            row("project", "needs_review", false),
            row("user", "active", false),
            row("builtin", "active", true),
        ]
    );
    let original = json!({ "scope": "project", "name": "pr" });
    context
        .save(json!({ "original": original, "scope": "project", "name": "pr", "text": "Ours" }))
        .await
        .expect("saved");
    assert_eq!(
        context.found("pr").await[0],
        row("project", "active", false)
    );
    assert_eq!(context.found("pr").await[1], row("user", "active", true));
    // The repository changes it: the approval was for the other text.
    context.write("work/.nerve/templates/pr.md", "Theirs\n");
    assert_eq!(
        context.found("pr").await[0],
        row("project", "needs_review", false)
    );
}

#[tokio::test]
async fn saving_creates_renames_and_moves_a_file_but_never_replaces_another() {
    let context = setup().await;
    let create = json!({ "scope": "user", "name": "one", "text": "  First {{cursor}}\n" });
    context.save(create.clone()).await.expect("created");
    let path = context.dir.path().join("agent/templates/one.md");
    assert_eq!(
        std::fs::read_to_string(path).expect("file"),
        "First {{cursor}}\n"
    );
    let again = context.save(create).await.expect_err("it exists");
    assert_eq!(
        (again.status, again.message.as_str()),
        (409, "/one already exists")
    );

    let original = json!({ "scope": "user", "name": "one" });
    let rename = json!({ "original": original, "scope": "user", "name": "two", "text": "Second" });
    context.save(rename).await.expect("renamed");
    assert!(!context.exists("agent/templates/one.md"));

    context.notices.0.lock().expect("notices").clear();
    let original = json!({ "scope": "user", "name": "two" });
    let share =
        json!({ "original": original, "scope": "project", "name": "two", "text": "Second" });
    context.save(share).await.expect("moved");
    assert!(!context.exists("agent/templates/two.md"));
    assert_eq!(
        context.found("two").await,
        [row("project", "active", false)]
    );
    assert_eq!(
        *context.notices.0.lock().expect("notices"),
        [json!({}), json!({ "projectId": "proj_a" })]
    );

    context.write("agent/templates/other.md", "Other\n");
    let original = json!({ "scope": "project", "name": "two" });
    let onto = json!({ "original": original, "scope": "user", "name": "other", "text": "Second" });
    assert_eq!(context.save(onto).await.expect_err("taken").status, 409);
    assert!(context.exists("work/.nerve/templates/two.md"));
}

#[tokio::test]
async fn a_deleted_template_can_be_restored_without_approving_it() {
    let context = setup().await;
    context.write("work/.nerve/templates/theirs.md", "Theirs\n");
    let delete = json!({ "projectId": "proj_a", "scope": "project", "name": "theirs" });
    let delete = serde_json::from_value(delete).expect("a request");
    context.templates.delete(delete).await.expect("deleted");
    assert!(context.found("theirs").await.is_empty());
    let restore =
        json!({ "scope": "project", "name": "theirs", "text": "Theirs", "unreviewed": true });
    context.save(restore).await.expect("restored");
    assert_eq!(
        context.found("theirs").await,
        [row("project", "needs_review", false)]
    );
}

#[tokio::test]
async fn files_that_cannot_be_used_are_reported() {
    let context = setup().await;
    context.write("agent/templates/Not Valid.md", "x");
    context.write("agent/templates/empty.md", " \n");
    context.write("agent/templates/notes.txt", "x");
    let listed = context.templates.list(None).await.expect("list");
    let codes: Vec<&str> = listed.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["invalid-name", "invalid-template"]);
    assert_eq!(listed.templates.len(), builtins::BUILTINS.len());
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_in_the_repository_is_neither_read_nor_written() {
    let context = setup().await;
    context.write("secret.txt", "secret");
    context.write("work/.nerve/templates/real.md", "x");
    let link = context.dir.path().join("work/.nerve/templates/linked.md");
    std::os::unix::fs::symlink(context.dir.path().join("secret.txt"), link).expect("link");
    assert!(context.found("linked").await.is_empty());
    let original = json!({ "scope": "project", "name": "linked" });
    let save = json!({ "original": original, "scope": "project", "name": "linked", "text": "y" });
    assert!(context.save(save).await.is_err());
    let secret = std::fs::read_to_string(context.dir.path().join("secret.txt"));
    assert_eq!(secret.expect("file"), "secret");
}

#[test]
fn built_in_names_are_valid_commands() {
    assert!(builtins::BUILTINS.iter().all(|(name, _)| valid_name(name)));
}
