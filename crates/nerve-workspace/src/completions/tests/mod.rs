use std::collections::HashMap;
use std::path::PathBuf;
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

#[derive(Default)]
struct History {
    events: Mutex<HashMap<String, Vec<Value>>>,
    reads: AtomicUsize,
}

impl ConversationHistory for History {
    fn metadata(&self, conversation_id: &str) -> Result<ConversationMeta, ServiceError> {
        let project_id = if conversation_id == "foreign" {
            "q"
        } else {
            "p"
        };
        let events = self.events.lock().unwrap();
        Ok(ConversationMeta {
            project_id: project_id.to_owned(),
            last_sequence: events.get(conversation_id).map_or(0, Vec::len) as u64,
        })
    }
    fn history(&self, conversation_id: &str, _limit: usize) -> Result<Vec<Value>, ServiceError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let events = self.events.lock().unwrap();
        Ok(events.get(conversation_id).cloned().unwrap_or_default())
    }
    fn project_directory(&self, project_id: &str) -> Result<PathBuf, ServiceError> {
        if project_id == "missing" {
            return Err(ServiceError::new(404, "NOT_FOUND", "Unknown project"));
        }
        Ok(PathBuf::from(PROJECT))
    }
}

struct Fixture {
    service: CompletionService,
    changes: Arc<Changes>,
    history: Arc<History>,
    clock: Arc<AtomicU64>,
    home: tempfile::TempDir,
}

fn fixture(providers: Vec<Arc<dyn CompletionProvider>>) -> Fixture {
    let home = tempfile::tempdir().unwrap();
    let changes = Arc::new(Changes::default());
    let history = Arc::new(History::default());
    let clock = Arc::new(AtomicU64::new(1_000_000));
    let mut deps = CompletionDependencies::new(
        home.path().to_owned(),
        providers,
        history.clone(),
        changes.clone(),
    );
    let time = clock.clone();
    deps.now = Some(Arc::new(move || time.load(Ordering::SeqCst)));
    deps.max_projects = 2;
    deps.max_contexts_per_project = 2;
    Fixture {
        service: CompletionService::new(deps).unwrap(),
        changes,
        history,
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

/// Absolute on every system.
const PROJECT: &str = if cfg!(windows) {
    "C:/work/project"
} else {
    "/work/project"
};

fn scope(conversation: Option<&str>) -> CompletionScope {
    CompletionScope {
        project_id: "p".to_owned(),
        conversation_id: conversation.map(str::to_owned),
    }
}

fn user_message(conversation: &str, text: &str) -> Value {
    json!({"conversationId": conversation, "type": "user_message", "payload": {"text": text}})
}
