use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use super::*;

/// One project, moved by the test.
#[derive(Default)]
struct Stored {
    directory: Mutex<String>,
    reads: AtomicUsize,
}

impl Projects for Stored {
    fn get(&self, id: &str) -> Option<Project> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let directory = self.directory.lock().expect("directory").clone();
        (!directory.is_empty()).then(|| {
            serde_json::from_value(json!({
                "id": id, "name": "one", "directory": directory,
                "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
            }))
            .expect("project")
        })
    }
    fn list(&self) -> Vec<Project> {
        Vec::new()
    }
}

#[test]
fn a_project_is_read_again_only_after_a_change() {
    let stored = Arc::new(Stored::default());
    *stored.directory.lock().expect("directory") = "/a".to_owned();
    let changes = Counter::default();
    let cached = CachedProjects::new(stored.clone(), changes.clone());
    let directory = || cached.get("proj_one").map(|project| project.directory);
    assert_eq!(directory().as_deref(), Some("/a"));
    assert_eq!(directory().as_deref(), Some("/a"));
    assert_eq!(stored.reads.load(Ordering::SeqCst), 1);

    *stored.directory.lock().expect("directory") = "/b".to_owned();
    changes.bump();
    assert_eq!(directory().as_deref(), Some("/b"));
    // Deleted: nothing stale is served, and a miss is not remembered.
    stored.directory.lock().expect("directory").clear();
    changes.bump();
    assert_eq!(directory(), None);
    *stored.directory.lock().expect("directory") = "/c".to_owned();
    assert_eq!(directory().as_deref(), Some("/c"));
}
