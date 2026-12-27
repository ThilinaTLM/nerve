//! Web Push for paired devices: the attention edges the app shows, only while
//! no connected client is active or muted. Payloads carry no transcript content.

pub mod attention;
pub mod send;
pub mod vapid;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use axum::http::StatusCode;
use nerve_contracts::{
    AccessPresenceReportParams, ConversationSummary, PushPayload, PushPayloadAttentionInputKind,
    PushPayloadAttentionReason as Reason, PushState, PushSubscription,
};
use tokio::runtime::Handle;
use tokio::sync::OnceCell;
use tokio_util::task::TaskTracker;

use self::attention::Tracker;
use self::send::{SendError, Urgency};
use self::vapid::VapidKeys;
use super::clock::Clock;
use super::devices::DeviceStore;
use crate::http::error::HttpError;

/// The window in which the user's own Stop silences the end of a turn.
const STOP_SUPPRESSION_MS: i64 = 30_000;
const TITLE_IMAGE_MARKER: char = '\u{E002}';

/// Where the service reads project names.
pub trait ProjectNames: Send + Sync {
    fn project_name(&self, project_id: &str) -> Option<String>;
}

#[derive(Default)]
struct State {
    tracker: Tracker,
    presence: HashMap<String, AccessPresenceReportParams>,
    /// Conversation to the time its suppression ends.
    stops: HashMap<String, i64>,
}

#[derive(Clone)]
pub struct PushService(Arc<Inner>);

struct Inner {
    devices: Arc<DeviceStore>,
    vapid_path: PathBuf,
    vapid: OnceCell<VapidKeys>,
    state: Mutex<State>,
    now: Clock,
    projects: OnceLock<Arc<dyn ProjectNames>>,
    sending: TaskTracker,
    /// Where deliveries run: `observe` is called from threads without a runtime.
    runtime: OnceLock<Handle>,
}

fn internal(error: impl std::fmt::Display) -> HttpError {
    HttpError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "INTERNAL_ERROR",
        error.to_string(),
    )
}

impl PushService {
    pub fn new(devices: Arc<DeviceStore>, vapid_path: PathBuf, now: Clock) -> Self {
        PushService(Arc::new(Inner {
            devices,
            vapid_path,
            vapid: OnceCell::new(),
            state: Mutex::default(),
            now,
            projects: OnceLock::new(),
            sending: TaskTracker::new(),
            runtime: OnceLock::new(),
        }))
    }

    async fn keys(&self) -> std::io::Result<&VapidKeys> {
        self.0
            .vapid
            .get_or_try_init(|| vapid::load_or_create(&self.0.vapid_path))
            .await
    }

    pub async fn state(&self, device: &str) -> Result<PushState, HttpError> {
        Ok(PushState {
            public_key: self.keys().await.map_err(internal)?.public_key.clone(),
            subscribed: self.0.devices.push_subscription(device).is_some(),
        })
    }

    pub async fn subscribe(
        &self,
        device: &str,
        subscription: PushSubscription,
    ) -> Result<PushState, HttpError> {
        let known = self
            .0
            .devices
            .set_push_subscription(device, Some(subscription))
            .await
            .map_err(internal)?;
        if !known {
            return Err(HttpError::new(
                StatusCode::NOT_FOUND,
                "DEVICE_NOT_FOUND",
                "Device not found.",
            ));
        }
        self.state(device).await
    }

    pub async fn unsubscribe(&self, device: &str) -> Result<PushState, HttpError> {
        self.clear(device).await;
        self.state(device).await
    }

    async fn clear(&self, device: &str) {
        if let Err(error) = self.0.devices.set_push_subscription(device, None).await {
            tracing::warn!(%error, "could not drop a push subscription");
        }
    }

    pub async fn send_test(&self, device: &str) -> Result<(), HttpError> {
        let subscription = self.0.devices.push_subscription(device).ok_or_else(|| {
            HttpError::new(
                StatusCode::CONFLICT,
                "PUSH_NOT_SUBSCRIBED",
                "Push is not enabled.",
            )
        })?;
        let sent = self
            .deliver(&subscription, &PushPayload::Test, Urgency::Normal)
            .await;
        let Err(error) = sent else {
            return Ok(());
        };
        let message = if error.gone() {
            self.clear(device).await;
            "The push service dropped this subscription. Enable push again."
        } else {
            "The push service rejected the notification."
        };
        Err(HttpError::new(
            StatusCode::BAD_GATEWAY,
            "PUSH_FAILED",
            message,
        ))
    }

    fn locked(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The latest report of one connected client; `release` ends it.
    pub fn report_presence(&self, owner: &str, presence: AccessPresenceReportParams) {
        self.locked().presence.insert(owner.to_owned(), presence);
    }

    pub fn release(&self, owner: &str) {
        self.locked().presence.remove(owner);
    }

    /// The user pressed Stop: the next finished or interrupted edge is silent.
    pub fn note_user_stop(&self, conversation: &str) {
        let until = (self.0.now)() + STOP_SUPPRESSION_MS;
        self.locked().stops.insert(conversation.to_owned(), until);
    }

    /// The quiet baseline, before the core recovers, so recovery still pushes.
    pub fn seed(
        &self,
        rows: impl IntoIterator<Item = ConversationSummary>,
        projects: Arc<dyn ProjectNames>,
    ) {
        let _ = self.0.projects.set(projects);
        if let Ok(runtime) = Handle::try_current() {
            let _ = self.0.runtime.set(runtime);
        }
        self.locked().tracker.seed(rows);
    }

    pub fn forget(&self, conversation: &str) {
        self.locked().tracker.forget(conversation);
    }

    /// A conversation changed. Delivery runs on its own task.
    pub fn observe(&self, summary: &ConversationSummary) {
        let reason = {
            let mut state = self.locked();
            let Some(reason) = state.tracker.observe(summary) else {
                return;
            };
            if matches!(reason, Reason::Finished | Reason::Interrupted)
                && state
                    .stops
                    .remove(&summary.id)
                    .is_some_and(|until| until >= (self.0.now)())
            {
                return;
            }
            if state.presence.values().any(|p| p.active || p.muted) {
                return;
            }
            reason
        };
        let payload = self.payload(summary, reason);
        let service = self.clone();
        let delivery = async move { service.push(payload, reason).await };
        match self.0.runtime.get() {
            Some(runtime) => self.0.sending.spawn_on(delivery, runtime),
            None => self.0.sending.spawn(delivery),
        };
    }

    /// Resolves once every push started so far has been delivered or dropped.
    pub async fn settled(&self) {
        self.0.sending.close();
        self.0.sending.wait().await;
        self.0.sending.reopen();
    }

    fn payload(&self, summary: &ConversationSummary, reason: Reason) -> PushPayload {
        let title = |title: &str| title.replace(TITLE_IMAGE_MARKER, "(image)");
        let asking = summary
            .pending_input
            .as_ref()
            .filter(|_| reason == Reason::Input);
        PushPayload::Attention {
            conversation_id: summary.id.clone(),
            open_conversation_id: asking
                .map_or(&summary.id, |input| &input.conversation_id)
                .clone(),
            reason,
            input_kind: asking.and_then(|input| input_kind(input.kind.as_str())),
            conversation_title: title(&summary.title),
            project_name: self
                .0
                .projects
                .get()
                .and_then(|names| names.project_name(&summary.project_id)),
            sub_agent_title: asking
                .filter(|input| input.conversation_id != summary.id)
                .map(|input| title(&input.conversation_title)),
        }
    }

    async fn push(&self, payload: PushPayload, reason: Reason) {
        let urgency = if matches!(reason, Reason::Input | Reason::Failed) {
            Urgency::High
        } else {
            Urgency::Normal
        };
        let targets = self.0.devices.subscribed();
        let sends = targets.iter().map(|(device, subscription)| {
            let payload = &payload;
            async move {
                match self.deliver(subscription, payload, urgency).await {
                    Ok(()) => {}
                    Err(error) if error.gone() => self.clear(device).await,
                    Err(error) => tracing::warn!("push delivery failed: {error}"),
                }
            }
        });
        futures::future::join_all(sends).await;
    }

    async fn deliver(
        &self,
        subscription: &PushSubscription,
        payload: &PushPayload,
        urgency: Urgency,
    ) -> Result<(), SendError> {
        let failed = SendError { status: None };
        let keys = self.keys().await.map_err(|_| failed)?;
        let client = push_client().ok_or(failed)?;
        let payload = nerve_compat::json::stringify(payload)
            .map(String::into_bytes)
            .map_err(|_| failed)?;
        send::send(&client, subscription, keys, payload, urgency).await
    }
}

/// A push service is never followed elsewhere: the endpoint is what the device
/// registered, and a redirect could leave HTTPS or reach this host's network.
fn push_client() -> Option<reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            nerve_net::builder()
                .ok()?
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .ok()
        })
        .clone()
}

fn input_kind(kind: &str) -> Option<PushPayloadAttentionInputKind> {
    serde_json::from_value(kind.into()).ok()
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
