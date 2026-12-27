use std::sync::{Mutex, PoisonError};

use nerve_contracts::Project;

use super::*;

#[derive(Default)]
struct Files {
    file: Mutex<Option<LaunchDefinitionFile>>,
    writes: Mutex<u32>,
    busy: bool,
}

impl Files {
    fn current(&self) -> LaunchDefinitionFile {
        let file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        file.clone().unwrap_or_else(empty_file)
    }
}

#[async_trait]
impl DefinitionFiles for Files {
    async fn load(&self, _project_id: &str) -> Result<LaunchDefinitionFile, ServiceError> {
        Ok(self.current())
    }

    async fn transact(&self, _project_id: &str, change: FileChange) -> Result<(), ServiceError> {
        if self.busy {
            return Err(ServiceError::new(409, "PROJECT_CONFIGURATION_BUSY", "busy"));
        }
        let mut file = self.current();
        if change(&mut file)? {
            *self.file.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
            *self.writes.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        }
        Ok(())
    }

    async fn problem(&self, _project_id: &str) -> Result<Option<FileProblem>, ServiceError> {
        Ok(None)
    }
}

struct OneProject;

impl Projects for OneProject {
    fn get(&self, id: &str) -> Option<Project> {
        (id == "proj_one").then(|| {
            serde_json::from_value(json!({
                "id": id, "name": "one", "directory": "/workspace",
                "createdAt": "2026-01-01T00:00:00.000Z",
                "updatedAt": "2026-01-01T00:00:00.000Z",
            }))
            .expect("project")
        })
    }

    fn list(&self) -> Vec<Project> {
        Vec::new()
    }
}

#[derive(Default)]
struct Events(Mutex<u32>);

impl Notices for Events {
    fn publish(&self, _kind: &str, _data: Value) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    }

    fn publish_ephemeral(&self, _kind: &str, _data: Value) {}
}

fn service(files: Files) -> (LaunchDefinitions, Arc<Files>, Arc<Events>) {
    let files = Arc::new(files);
    let events = Arc::new(Events::default());
    let service = LaunchDefinitions::new(files.clone(), Arc::new(OneProject), events.clone());
    (service, files, events)
}

fn config() -> CreateLaunchDefinitionRequest {
    serde_json::from_value(json!({ "command": "pnpm dev", "runPolicy": "single" }))
        .expect("request")
}

fn update() -> UpdateLaunchDefinitionRequest {
    serde_json::from_value(json!({ "command": "pnpm dev", "runPolicy": "single" }))
        .expect("request")
}

const P: &str = "proj_one";

fn definition_ref(id: &str) -> Option<LaunchCatalogEntryRef> {
    Some(LaunchCatalogEntryRef::Definition { id: id.to_owned() })
}

fn folder_entry(id: &str) -> LaunchCatalogEntryRef {
    LaunchCatalogEntryRef::Folder { id: id.to_owned() }
}

#[tokio::test]
async fn orders_folders_and_definitions_together_with_revisions() {
    let (service, files, events) = service(Files::default());
    let start = service.catalog(P).await.expect("catalog").revision;
    let (a, ra) = service
        .create_folder(P, "A", None, None, &start)
        .await
        .expect("a");
    let (b, rb) = service
        .create_folder(P, "B", None, None, &ra)
        .await
        .expect("b");
    let (d, mut revision) = service.create(P, config(), &rb).await.expect("d");
    assert_eq!(d.order, 2);
    let error = service
        .create_folder(P, " a ", None, None, &revision)
        .await
        .expect_err("name");
    assert_eq!(error.code, "LAUNCH_FOLDER_NAME_CONFLICT");
    assert!(
        service
            .rename_folder(P, &b.id, "a", &revision)
            .await
            .is_err()
    );
    let error = service.create(P, config(), &ra).await.expect_err("stale");
    assert_eq!(error.code, "LAUNCH_CATALOG_CONFLICT");

    let entry = definition_ref(&d.id).expect("ref");
    revision = service
        .move_entry(P, entry.clone(), Some(a.id.clone()), None, &revision)
        .await
        .expect("move");
    let error = service
        .delete_folder(P, &a.id, &revision)
        .await
        .expect_err("not empty");
    assert_eq!(error.code, "LAUNCH_FOLDER_NOT_EMPTY");
    revision = service
        .move_entry(
            P,
            folder_entry(&b.id),
            Some(a.id.clone()),
            definition_ref(&d.id),
            &revision,
        )
        .await
        .expect("nest");

    let cases = [
        (
            folder_entry(&a.id),
            Some(b.id.clone()),
            None,
            "LAUNCH_CATALOG_INVALID_MOVE",
        ),
        (
            folder_entry(&a.id),
            Some(a.id.clone()),
            None,
            "LAUNCH_CATALOG_INVALID_MOVE",
        ),
        (
            folder_entry(&b.id),
            None,
            definition_ref(&d.id),
            "LAUNCH_CATALOG_INVALID_ANCHOR",
        ),
        (
            folder_entry(&a.id),
            None,
            Some(folder_entry(&a.id)),
            "LAUNCH_CATALOG_INVALID_ANCHOR",
        ),
        (
            folder_entry(&a.id),
            Some("launchfolder_x".to_owned()),
            None,
            "LAUNCH_FOLDER_NOT_FOUND",
        ),
        (
            folder_entry(&a.id),
            None,
            definition_ref("launchdef_x"),
            "LAUNCH_CATALOG_ENTRY_NOT_FOUND",
        ),
    ];
    for (entry, parent, before, code) in cases {
        let error = service
            .move_entry(P, entry, parent, before, &revision)
            .await
            .expect_err(code);
        assert_eq!(error.code, code);
    }

    // Writes that change nothing keep the revision, the timestamp and stay silent.
    let writes = *files.writes.lock().expect("writes");
    let published = *events.0.lock().expect("events");
    let same = service
        .move_entry(P, entry, Some(a.id.clone()), None, &revision)
        .await
        .expect("same place");
    let (unchanged, again) = service
        .update(P, &d.id, update(), &revision)
        .await
        .expect("same fields");
    assert_eq!((same, again), (revision.clone(), revision.clone()));
    assert_eq!(unchanged.updated_at, d.updated_at);
    assert_eq!(*files.writes.lock().expect("writes"), writes);
    assert_eq!(*events.0.lock().expect("events"), published);

    let catalog = service.catalog(P).await.expect("catalog");
    assert_eq!(catalog.definitions[0].order, 1);
    revision = service.remove(P, &d.id, &revision).await.expect("remove");
    revision = service
        .delete_folder(P, &b.id, &revision)
        .await
        .expect("b gone");
    service
        .delete_folder(P, &a.id, &revision)
        .await
        .expect("a gone");
    assert!(
        service
            .catalog(P)
            .await
            .expect("catalog")
            .folders
            .is_empty()
    );
}

fn file(value: Value) -> LaunchDefinitionFile {
    serde_json::from_value(value).expect("file")
}

#[test]
fn migrates_v1_and_digests_like_the_old_server() {
    let v1 = json!({ "version": 1, "definitions": [{
        "id": "launchdef_b", "scope": { "kind": "project", "projectId": "proj_old" },
        "label": "Same", "command": "pnpm dev",
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }, {
        "id": "launchdef_a", "scope": { "kind": "project" }, "command": "x",
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }] });
    let migrated = file(migrate_v1(v1).expect("migrate"));
    assert_eq!(migrated.definitions[1].order, 1);
    let revision = catalog_revision(&migrated).expect("revision");
    let mut reversed = migrated.clone();
    reversed.definitions.reverse();
    assert_eq!(catalog_revision(&reversed).expect("revision"), revision);
    reversed.definitions[0].order = 0;
    assert_ne!(catalog_revision(&reversed).expect("revision"), revision);
    // sha256 of `{"definitions":[],"folders":[],"version":2}`.
    assert_eq!(
        catalog_revision(&empty_file()).expect("revision"),
        "c34f450df20108f26c2d8c7a7680ae146ca827405a8eee86886be20882750e83"
    );
}

#[tokio::test]
async fn reports_a_held_lock_and_unknown_things() {
    let (service, ..) = service(Files {
        busy: true,
        ..Default::default()
    });
    let revision = service.catalog(P).await.expect("catalog").revision;
    let error = service
        .create(P, config(), &revision)
        .await
        .expect_err("busy");
    assert_eq!(
        (error.status, error.code.as_str()),
        (409, "LAUNCH_CATALOG_BUSY")
    );
    let error = service.get(P, "launchdef_x").await.expect_err("missing");
    assert_eq!(error.code, "TASK_DEFINITION_NOT_FOUND");
    let error = service.catalog("proj_two").await.expect_err("project");
    assert_eq!(error.status, 404);
}
