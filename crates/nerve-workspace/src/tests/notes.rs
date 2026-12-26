use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

use super::*;

#[derive(Default)]
struct Published(Mutex<Vec<String>>);

impl Notices for Published {
    fn publish(&self, kind: &str, _data: Value) {
        self.0.lock().expect("published").push(kind.to_owned());
    }
    fn publish_ephemeral(&self, kind: &str, data: Value) {
        self.publish(kind, data);
    }
}

#[tokio::test]
async fn notes_belong_to_their_project() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("nerve.sqlite");
    let db = Arc::new(Db::open(&path, Arc::new(|_| {})).expect("open"));
    db.call(|session| {
        let sql = "INSERT INTO project VALUES (?, ?, '/tmp', '2026-01-01', '2026-01-01')";
        for id in ["proj_a", "proj_b"] {
            session.conn().execute(sql, [id, id]).expect("project");
        }
        Ok::<_, DbError>(())
    })
    .await
    .expect("projects");
    let published = Arc::new(Published::default());
    let next = AtomicUsize::new(0);
    let notes = ScratchNotes::new(
        db,
        published.clone(),
        Arc::new(move || format!("note_{}", next.fetch_add(1, Ordering::SeqCst))),
    );

    let created = notes
        .create("proj_a", CreateScratchNoteRequest::default())
        .await
        .expect("create");
    assert_eq!(created.title, "Untitled note");
    let patch = UpdateScratchNoteRequest {
        content: Some("text".to_owned()),
        ..Default::default()
    };
    let other = notes.update("proj_b", &created.id, patch.clone()).await;
    assert_eq!(
        other.expect_err("other project").message,
        "Scratch note not found"
    );
    let updated = notes
        .update("proj_a", &created.id, patch)
        .await
        .expect("update");
    assert_eq!(
        (updated.title.as_str(), updated.content.as_str()),
        ("Untitled note", "text")
    );
    assert_eq!(notes.list("proj_a").await.expect("list"), [updated]);
    assert!(notes.list("proj_missing").await.is_err());
    notes.remove("proj_a", &created.id).await.expect("remove");
    assert!(notes.list("proj_a").await.expect("list").is_empty());
    assert_eq!(published.0.lock().expect("published").len(), 3);
}
