//! Projects that live in memory.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use nerve_contracts::Project;
use serde_json::json;

use crate::ports::Projects;

/// Ids and directories; a test may move a project.
pub(crate) struct FakeProjects(Mutex<Vec<(String, String)>>);

impl FakeProjects {
    pub(crate) fn new(projects: &[(&str, &Path)]) -> Arc<Self> {
        let projects = projects
            .iter()
            .map(|(id, directory)| ((*id).into(), directory.to_string_lossy().into_owned()))
            .collect();
        Arc::new(Self(Mutex::new(projects)))
    }

    pub(crate) fn move_to(&self, id: &str, directory: &Path) {
        for held in self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter_mut()
        {
            if held.0 == id {
                held.1 = directory.to_string_lossy().into_owned();
            }
        }
    }
}

impl Projects for FakeProjects {
    fn get(&self, id: &str) -> Option<Project> {
        self.list().into_iter().find(|project| project.id == id)
    }

    fn list(&self) -> Vec<Project> {
        let held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.iter()
            .filter_map(|(id, directory)| {
                serde_json::from_value(json!({
                    "id": id, "name": id, "directory": directory,
                    "createdAt": "2026-01-01T00:00:00.000Z",
                    "updatedAt": "2026-01-01T00:00:00.000Z",
                }))
                .ok()
            })
            .collect()
    }
}
