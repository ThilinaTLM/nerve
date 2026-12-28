//! Notifications, shown by `Notifications.java`.

use std::sync::{LazyLock, Mutex};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use jni::objects::{JClass, JString};
use jni::{EnvUnowned, jni_sig, jni_str};
use nerve_app::android::Notifications;

use crate::activity::call;

pub struct System;

impl Notifications for System {
    fn show(&self, tag: &str, title: &str, body: &str, urgent: bool) {
        let method = if urgent {
            jni_str!("showUrgent")
        } else {
            jni_str!("showFinished")
        };
        let signature = jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V");
        if let Err(e) = call(method, signature, &[tag, title, body]) {
            tracing::warn!("showing a notification: {e}");
        }
    }

    fn withdraw(&self, tag: &str) {
        let signature = jni_sig!("(Ljava/lang/String;)V");
        if let Err(e) = call(jni_str!("withdraw"), signature, &[tag]) {
            tracing::warn!("withdrawing a notification: {e}");
        }
    }

    fn allowed(&self) -> bool {
        call(jni_str!("notificationsAllowed"), jni_sig!("()Z"), &[])
            .unwrap_or_else(|e| {
                tracing::warn!("reading the notification permission: {e}");
                None
            })
            .unwrap_or(false)
    }

    fn ask(&self) {
        if let Err(e) = call(jni_str!("askForNotifications"), jni_sig!("()V"), &[]) {
            tracing::warn!("asking for the notification permission: {e}");
        }
    }

    fn manage(&self) {
        if let Err(e) = call(jni_str!("manageNotifications"), jni_sig!("()V"), &[]) {
            tracing::warn!("opening the notification settings: {e}");
        }
    }
}

/// Both ends, as a tap can start the app and then comes before `android_main`.
type Taps = (
    UnboundedSender<String>,
    Mutex<Option<UnboundedReceiver<String>>>,
);

static TAPS: LazyLock<Taps> = LazyLock::new(|| {
    let (sender, receiver) = unbounded();
    (sender, Mutex::new(Some(receiver)))
});

/// The tags of tapped notifications. Taken once.
pub fn taps() -> UnboundedReceiver<String> {
    let receiver = TAPS.1.lock().unwrap_or_else(|e| e.into_inner()).take();
    receiver.unwrap_or_else(|| unbounded().1)
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_nerve_android_NerveActivity_nativeTapped<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    tag: JString<'local>,
) {
    let _ = env
        .with_env(|env| -> jni::errors::Result<()> {
            let _ = TAPS.0.unbounded_send(tag.try_to_string(env)?);
            Ok(())
        })
        .into_outcome();
}
