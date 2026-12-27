//! Whether dictation can record (the web's `dictation-readiness.ts` and
//! `dictationStatus`): `transcription.status`, kept current by
//! `transcription.changed`, one per app.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription};
use serde_json::{Value, json};

use crate::hub::{Hub, HubEvent};
use crate::settings::api::{Method, SettingsApi, daemon_api};

/// Why the mic opens Settings › Dictation instead of recording, as its title;
/// `None` when it can record.
pub fn setup_title(dictation: &Value) -> Option<&'static str> {
    if dictation["ready"] != false {
        return None;
    }
    Some(match dictation["reason"].as_str() {
        Some("chatgpt_not_connected") => "Connect ChatGPT for dictation",
        Some("model_downloading") => "Dictation model is downloading",
        _ => "Set up dictation",
    })
}

/// What a click on the idle mic does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicStart {
    Record,
    OpenSettings,
    /// Nothing is known yet: ask the daemon before taking the microphone.
    Ask,
}

pub fn mic_start(dictation: Option<&Value>) -> MicStart {
    match dictation {
        None => MicStart::Ask,
        Some(dictation) if setup_title(dictation).is_some() => MicStart::OpenSettings,
        Some(_) => MicStart::Record,
    }
}

pub struct DictationStatus {
    hub: Entity<Hub>,
    api: Rc<dyn SettingsApi>,
    /// `DictationState`; `None` until the daemon answers.
    dictation: Option<Value>,
    /// A reply to an older request never replaces a newer status.
    version: u64,
    _subscription: Subscription,
}

struct GlobalStatus(Entity<DictationStatus>);

impl Global for GlobalStatus {}

pub fn dictation_status(hub: &Entity<Hub>, cx: &mut App) -> Entity<DictationStatus> {
    if let Some(status) = cx.try_global::<GlobalStatus>()
        && status.0.read(cx).hub == *hub
    {
        return status.0.clone();
    }
    let api = daemon_api(hub, cx);
    let status = cx.new(|cx| DictationStatus::new(hub.clone(), api, cx));
    cx.set_global(GlobalStatus(status.clone()));
    status
}

impl DictationStatus {
    fn new(hub: Entity<Hub>, api: Rc<dyn SettingsApi>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
            HubEvent::Connected | HubEvent::WorkbenchConnected => this.refresh(cx, |_, _| {}),
            HubEvent::WorkbenchNotice { event_type, data }
                if event_type == "transcription.changed" =>
            {
                this.version += 1;
                this.dictation = Some(data["dictation"].clone()).filter(Value::is_object);
                cx.notify();
            }
            _ => {}
        });
        let mut this = Self {
            hub,
            api,
            dictation: None,
            version: 0,
            _subscription: subscription,
        };
        this.refresh(cx, |_, _| {});
        this
    }

    pub fn dictation(&self) -> Option<&Value> {
        self.dictation.as_ref()
    }

    /// Reads the status, then runs `then` with why it could not be read.
    pub fn refresh(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(Result<(), String>, &mut App) + 'static,
    ) {
        self.version += 1;
        let version = self.version;
        let reply = self.api.call(Method::TranscriptionStatus, json!({}));
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                let result = reply.and_then(|status| {
                    if this.version == version {
                        this.dictation = Some(status["dictation"].clone()).filter(Value::is_object);
                        cx.notify();
                    }
                    match this.dictation {
                        Some(_) => Ok(()),
                        None => Err("the daemon reported no dictation state".into()),
                    }
                });
                cx.defer(move |cx| then(result, cx));
            });
        })
        .detach();
    }
}
