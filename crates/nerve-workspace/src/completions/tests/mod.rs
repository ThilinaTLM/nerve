use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use nerve_contracts::{CompletionScope, CompletionSearchParams};
use serde_json::{Value, json};

use super::*;
use crate::ServiceError;
use crate::ports::Notices;

mod providers;
mod service;
mod units;

#[derive(Default)]
struct Changes(Mutex<Vec<Value>>);

impl Notices for Changes {
    fn publish(&self, _kind: &str, data: Value) {
        self.0.lock().unwrap().push(data);
    }
    fn publish_ephemeral(&self, _kind: &str, _data: Value) {}
}

struct Conversations;

impl ConversationProjects for Conversations {
    fn project_of(&self, conversation_id: &str) -> Result<String, ServiceError> {
        let foreign = conversation_id == "foreign";
        Ok(if foreign { "q" } else { "p" }.to_owned())
    }
    fn check_project(&self, project_id: &str) -> Result<(), ServiceError> {
        if project_id == "missing" {
            return Err(ServiceError::new(404, "NOT_FOUND", "Unknown project"));
        }
        Ok(())
    }
}

struct Fixture {
    service: CompletionService,
    changes: Arc<Changes>,
    clock: Arc<AtomicU64>,
    home: tempfile::TempDir,
}

fn fixture(providers: Vec<Arc<dyn CompletionProvider>>) -> Fixture {
    let home = tempfile::tempdir().unwrap();
    let changes = Arc::new(Changes::default());
    let clock = Arc::new(AtomicU64::new(1_000_000));
    let mut deps = CompletionDependencies::new(
        home.path().to_owned(),
        providers,
        Arc::new(Conversations),
        changes.clone(),
    );
    let time = clock.clone();
    deps.now = Some(Arc::new(move || time.load(Ordering::SeqCst)));
    deps.max_projects = 2;
    deps.max_contexts_per_project = 2;
    Fixture {
        service: CompletionService::new(deps).unwrap(),
        changes,
        clock,
        home,
    }
}

fn params(q: &str, conversation: Option<&str>) -> CompletionSearchParams {
    CompletionSearchParams {
        project_id: "p".to_owned(),
        conversation_id: conversation.map(str::to_owned),
        q: q.to_owned(),
        limit: 21,
    }
}
