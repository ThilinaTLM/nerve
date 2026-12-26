//! An activity inbox that records what git tells it.

use std::sync::{Arc, Mutex};

use nerve_git::cli::SafeFailure;

use crate::ServiceError;
use crate::activity::{ActivityActions, ActivityStart, Progress};
use crate::git::activity::{GitActivities, GitActivity};

#[derive(Clone, Default)]
pub(crate) struct Entry {
    pub id: String,
    pub parent: Option<String>,
    pub kind: String,
    pub title: String,
    pub status: String,
    pub terminals: usize,
    pub failure: Option<SafeFailure>,
    pub cancellable: Option<bool>,
}

#[derive(Clone, Default)]
pub(crate) struct Recorder {
    pub entries: Arc<Mutex<Vec<Entry>>>,
    /// Makes `start` fail.
    pub unavailable: Arc<Mutex<bool>>,
}

impl Recorder {
    pub fn all(&self) -> Vec<Entry> {
        self.entries.lock().expect("entries").clone()
    }

    pub fn get(&self, id: &str) -> Entry {
        self.all()
            .into_iter()
            .find(|entry| entry.id == id)
            .expect("activity")
    }
}

struct Handle {
    id: String,
    recorder: Recorder,
}

impl Handle {
    fn change(&self, change: impl FnOnce(&mut Entry)) {
        let mut entries = self.recorder.entries.lock().expect("entries");
        if let Some(entry) = entries.iter_mut().find(|entry| entry.id == self.id) {
            change(entry);
        }
    }

    fn finish(&self, status: &str, failure: Option<SafeFailure>) {
        self.change(|entry| {
            entry.terminals += 1;
            entry.status = status.to_owned();
            entry.failure = failure;
        });
    }
}

impl GitActivity for Handle {
    fn id(&self) -> &str {
        &self.id
    }
    fn progress(&self, patch: Progress) {
        self.change(|entry| {
            entry.status = if patch.queued { "queued" } else { "running" }.to_owned();
            entry.cancellable = patch.cancellable.or(entry.cancellable);
        });
    }
    fn progress_line(&self, _: String, _: Option<nerve_contracts::ActivityProgress>) {}
    fn succeed(&self) {
        self.finish("succeeded", None);
    }
    fn fail(&self, failure: &SafeFailure) {
        self.finish("failed", Some(failure.clone()));
    }
    fn cancelled(&self) {
        self.finish("cancelled", None);
    }
    fn interrupt(&self) {
        self.finish("interrupted", None);
    }
}

impl GitActivities for Recorder {
    fn start(
        &self,
        input: ActivityStart,
        _actions: Arc<dyn ActivityActions>,
    ) -> Result<Arc<dyn GitActivity>, ServiceError> {
        if *self.unavailable.lock().expect("flag") {
            return Err(ServiceError::internal("reporting unavailable"));
        }
        let mut entries = self.entries.lock().expect("entries");
        let id = input
            .id
            .unwrap_or_else(|| format!("test-{}", entries.len()));
        entries.push(Entry {
            id: id.clone(),
            parent: input.parent_id,
            kind: input.kind,
            title: input.title,
            status: if input.queued { "queued" } else { "running" }.to_owned(),
            ..Entry::default()
        });
        Ok(Arc::new(Handle {
            id,
            recorder: self.clone(),
        }))
    }
}
