//! The permission to use the microphone, which `NerveActivity.java` asks for.

use std::sync::Mutex;

use futures::channel::oneshot;
use jni::objects::JClass;
use jni::sys::jboolean;
use jni::{EnvUnowned, jni_sig, jni_str};

use crate::activity::call;

/// Who waits for the user's answer.
static WAITING: Mutex<Option<oneshot::Sender<bool>>> = Mutex::new(None);

/// Whether the user lets Nerve use the microphone; asks them if needed.
pub fn ask() -> oneshot::Receiver<bool> {
    let (sender, receiver) = oneshot::channel();
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = Some(sender);
    if let Err(e) = call(jni_str!("askForMicrophone"), jni_sig!("()V"), &[]) {
        tracing::error!("asking for the microphone permission: {e}");
        answer(false);
    }
    receiver
}

fn answer(allowed: bool) {
    let waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(waiting) = waiting {
        let _ = waiting.send(allowed);
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_nerve_android_NerveActivity_nativeMicrophone<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    allowed: jboolean,
) {
    answer(allowed);
}
