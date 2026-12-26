use nerve_contracts::Project;

use super::*;

struct One(Project);

impl Projects for One {
    fn get(&self, id: &str) -> Option<Project> {
        (id == self.0.id).then(|| self.0.clone())
    }
    fn list(&self) -> Vec<Project> {
        vec![self.0.clone()]
    }
}

#[tokio::test]
async fn reads_older_files_and_writes_changes_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let directory = dir.path().join("work");
    let legacy = directory.join(".nerve/launches");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(
        legacy.join("definitions.json"),
        r#"{"version":1,"definitions":[{"id":"launchdef_1","scope":{"kind":"project"},
            "command":"serve","createdAt":"2026-01-01T00:00:00.000Z",
            "updatedAt":"2026-01-01T00:00:00.000Z"}]}"#,
    )
    .unwrap();
    let project: Project = serde_json::from_value(serde_json::json!({
        "id": "proj_one", "name": "one", "directory": directory,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .unwrap();
    let files = ProjectDefinitionFiles::new(
        ProjectMigration::new(dir.path().join("home"), None),
        Arc::new(One(project)),
    );
    let file = files.load("proj_one").await.unwrap();
    assert_eq!(file.definitions.len(), 1);
    assert!(files.problem("proj_one").await.unwrap().is_none());
    let change: FileChange = Box::new(|file| {
        file.definitions.clear();
        Ok(true)
    });
    files.transact("proj_one", change).await.unwrap();
    assert!(files.load("proj_one").await.unwrap().definitions.is_empty());
    let refused: FileChange = Box::new(|_| Err(ServiceError::new(409, "NO", "no")));
    assert_eq!(
        files.transact("proj_one", refused).await.unwrap_err().code,
        "NO"
    );
}
