//! Projects for the calls made on every keystroke (`@` completions, file search),
//! without a database read each time.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use nerve_config::fence::Counter;
use nerve_contracts::Project;
use nerve_workspace::ports::Projects;

pub struct CachedProjects {
    inner: Arc<dyn Projects>,
    /// Moves after every committed project create, update and delete, before the reply.
    changes: Counter,
    /// The projects read since the change counter had this value.
    found: Mutex<(u64, HashMap<String, Project>)>,
}

impl CachedProjects {
    pub fn new(inner: Arc<dyn Projects>, changes: Counter) -> Self {
        Self {
            inner,
            changes,
            found: Mutex::default(),
        }
    }
}

impl Projects for CachedProjects {
    fn get(&self, id: &str) -> Option<Project> {
        // Read before the database: a change in between drops what is read now.
        let current = self.changes.get();
        {
            let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
            if found.0 != current {
                *found = (current, HashMap::new());
            }
            if let Some(project) = found.1.get(id) {
                return Some(project.clone());
            }
        }
        let project = self.inner.get(id)?;
        let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        if found.0 == current {
            found.1.insert(id.to_owned(), project.clone());
        }
        Some(project)
    }

    fn list(&self) -> Vec<Project> {
        self.inner.list()
    }
}

#[cfg(test)]
#[path = "tests/projects.rs"]
mod tests;
