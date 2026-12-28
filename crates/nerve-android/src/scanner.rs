//! Scanning a QR code with the camera (`ScanActivity.java`).

use std::sync::Mutex;

use futures::channel::oneshot;
use jni::objects::{JClass, JString};
use jni::sys::jboolean;
use jni::{EnvUnowned, jni_sig, jni_str};
use nerve_app::android::Scan;

use crate::activity::call;

/// Who waits for the scan on screen.
static WAITING: Mutex<Option<oneshot::Sender<Scan>>> = Mutex::new(None);

pub fn scan() -> oneshot::Receiver<Scan> {
    let (sender, receiver) = oneshot::channel();
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = Some(sender);
    if let Err(e) = call(jni_str!("scan"), jni_sig!("()V"), &[]) {
        tracing::error!("opening the scanner: {e}");
        finish(Scan::Cancelled);
    }
    receiver
}

fn finish(scan: Scan) {
    let waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(waiting) = waiting {
        let _ = waiting.send(scan);
    }
}

/// The scanner closed; `code` is empty when it read nothing.
#[unsafe(no_mangle)]
extern "system" fn Java_dev_nerve_android_NerveActivity_nativeScanned<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    code: JString<'local>,
    no_camera: jboolean,
) {
    let mut text = String::new();
    let _ = env
        .with_env(|env| -> jni::errors::Result<()> {
            text = code.try_to_string(env)?;
            Ok(())
        })
        .into_outcome();
    finish(match text {
        text if !text.is_empty() => Scan::Code(text),
        _ if no_camera => Scan::NoCamera,
        _ => Scan::Cancelled,
    });
}
