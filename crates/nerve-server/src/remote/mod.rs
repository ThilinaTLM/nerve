//! Remote access: how other devices reach this server. The user chooses one
//! [`Transport`]; every one of them ends in the same router, pairing and gate.
//!
//! To add one: a [`RemoteAccessMethod`], a transport here, and its row on the app's
//! settings page.

pub mod iroh;
pub mod lan;
pub mod tunnel;

use std::sync::{Arc, Mutex as StdMutex, PoisonError};

use async_trait::async_trait;
use nerve_config::home::HomeSettings;
use nerve_contracts::{RemoteAccessMethod, RemoteAccessState, RemoteAccessStatus};
use nerve_protocol::ports::NoticeSink;
use serde_json::{Value, json};
use tokio::sync::Mutex;

/// One way in. It reads its own settings and reports to the [`Board`].
#[async_trait]
pub trait Transport: Send + Sync {
    fn method(&self) -> RemoteAccessMethod;
    /// Starts, stops, or takes changed settings. On again retries after a problem.
    async fn apply(&self, on: bool);
    /// The daemon shuts down.
    async fn close(&self);
}

/// The status of the chosen method, and who hears of it.
pub struct Board {
    shown: StdMutex<RemoteAccessStatus>,
    notices: Arc<dyn NoticeSink>,
}

impl Board {
    pub fn new(notices: Arc<dyn NoticeSink>) -> Self {
        Board {
            shown: StdMutex::new(off(RemoteAccessMethod::Lan)),
            notices,
        }
    }

    pub fn status(&self) -> RemoteAccessStatus {
        let shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        shown.clone()
    }

    fn show(&self, next: RemoteAccessStatus, only: Option<RemoteAccessMethod>) {
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        if *shown == next || only.is_some_and(|method| method != shown.method) {
            return;
        }
        *shown = next.clone();
        // Under the lock, so that clients hear of changes in their order.
        self.notices
            .publish("access.remote_changed", json!({ "remoteAccess": next }));
    }

    fn choose(&self, method: RemoteAccessMethod) {
        if self.status().method != method {
            self.show(off(method), None);
        }
    }

    /// What a method that is not chosen reports is not shown.
    pub fn report(&self, method: RemoteAccessMethod, status: RemoteAccessState) {
        self.show(RemoteAccessStatus { method, status }, Some(method));
    }
}

fn off(method: RemoteAccessMethod) -> RemoteAccessStatus {
    RemoteAccessStatus {
        method,
        status: RemoteAccessState::Off,
    }
}

/// The saved `network` settings.
fn network(settings: &HomeSettings) -> anyhow::Result<Value> {
    let mut settings = serde_json::to_value(settings.current().settings()?)?;
    Ok(settings["application"]["network"].take())
}

/// The chosen method, and whether remote access is on.
fn wanted(settings: &HomeSettings) -> anyhow::Result<(RemoteAccessMethod, bool)> {
    let remote = &network(settings)?["remoteAccess"];
    let method = match &remote["method"] {
        Value::Null => RemoteAccessMethod::Lan,
        method => serde_json::from_value(method.clone())?,
    };
    Ok((method, remote["enabled"] == true))
}

struct Inner {
    transports: Vec<Arc<dyn Transport>>,
    board: Arc<Board>,
    settings: HomeSettings,
    applying: Mutex<()>,
}

#[derive(Clone)]
pub struct RemoteAccess(Arc<Inner>);

impl RemoteAccess {
    pub fn new(
        transports: Vec<Arc<dyn Transport>>,
        board: Arc<Board>,
        settings: HomeSettings,
    ) -> Self {
        Self(Arc::new(Inner {
            transports,
            board,
            settings,
            applying: Mutex::default(),
        }))
    }

    pub fn status(&self) -> RemoteAccessStatus {
        self.0.board.status()
    }

    /// Brings the transports in line with the saved settings, one call at a time: the
    /// others stop before the chosen one starts.
    pub async fn apply(&self) {
        let _applying = self.0.applying.lock().await;
        let (method, on) = match wanted(&self.0.settings) {
            Ok(wanted) => wanted,
            Err(error) => {
                tracing::warn!(%error, "cannot read the remote access settings");
                return;
            }
        };
        let transports = &self.0.transports;
        for other in transports.iter().filter(|t| t.method() != method) {
            other.apply(false).await;
        }
        self.0.board.choose(method);
        for chosen in transports.iter().filter(|t| t.method() == method) {
            chosen.apply(on).await;
        }
    }

    pub async fn close(&self) {
        futures::future::join_all(self.0.transports.iter().map(|t| t.close())).await;
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
