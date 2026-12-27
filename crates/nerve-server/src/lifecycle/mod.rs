//! The one `ServerLifecycle` value the server reports, and the storage phase
//! that moves it.

pub mod startup;

use nerve_contracts::{
    ServerLifecycle, ServerLifecycleFailure, ServerLifecycleProgress, ServerLifecycleState,
};
use serde_json::{Value, json};
use tokio::sync::watch;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const UPGRADING_MESSAGE: &str = "Upgrading local storage";

pub struct Lifecycle {
    value: watch::Sender<ServerLifecycle>,
}

impl Lifecycle {
    pub fn new(started_at: String) -> Self {
        let initial = ServerLifecycle {
            state: ServerLifecycleState::Starting,
            version: VERSION.to_owned(),
            started_at,
            message: "Starting".to_owned(),
            progress: None,
            failure: None,
        };
        Lifecycle {
            value: watch::Sender::new(initial),
        }
    }

    pub fn get(&self) -> ServerLifecycle {
        self.value.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<ServerLifecycle> {
        self.value.subscribe()
    }

    /// `/health`, in every state.
    pub fn health(&self) -> Value {
        json!({ "status": "ok", "version": VERSION, "lifecycle": self.value.borrow().state })
    }

    pub fn starting(&self) {
        self.set(ServerLifecycleState::Starting, "Starting", None, None);
    }

    pub fn upgrading(&self, progress: ServerLifecycleProgress) {
        self.set(
            ServerLifecycleState::Upgrading,
            UPGRADING_MESSAGE,
            Some(progress),
            None,
        );
    }

    pub fn ready(&self) {
        self.set(ServerLifecycleState::Ready, "Ready", None, None);
    }

    pub fn failed(&self, failure: ServerLifecycleFailure) {
        let message = failure.message.clone();
        self.set(ServerLifecycleState::Failed, &message, None, Some(failure));
    }

    fn set(
        &self,
        state: ServerLifecycleState,
        message: &str,
        progress: Option<ServerLifecycleProgress>,
        failure: Option<ServerLifecycleFailure>,
    ) {
        self.value.send_modify(|value| {
            value.state = state;
            value.message = message.to_owned();
            value.progress = progress;
            value.failure = failure;
        });
    }
}
