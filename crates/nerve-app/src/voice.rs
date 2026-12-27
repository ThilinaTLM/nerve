//! Dictation: one recording at a time, app-wide.

use std::sync::{Arc, Weak};
use std::time::Duration;

#[cfg_attr(target_family = "wasm", path = "voice/browser.rs")]
mod recorder;
mod wav;

pub use recorder::VoiceRecorder;

/// A finished recording: a 16 kHz mono 16-bit PCM WAV file.
pub struct Recording {
    pub wav: Vec<u8>,
    pub duration: Duration,
}

/// Which editor records, app-wide: the microphone serves one at a time.
/// The recording editor holds a [`VoiceLease`]; the global only keeps a weak
/// handle, so a lease that is dropped (even with its editor) frees the mic.
#[derive(Default)]
pub struct VoiceLock(Weak<()>);

impl gpui::Global for VoiceLock {}

/// Proof of owning the microphone; give it back with [`VoiceLease::release`].
/// Held for its lifetime only.
pub struct VoiceLease(#[allow(dead_code)] Arc<()>);

impl VoiceLock {
    /// Takes the microphone, or `None` while another editor records.
    pub fn acquire(cx: &mut gpui::App) -> Option<VoiceLease> {
        if Self::busy(cx) {
            return None;
        }
        let token = Arc::new(());
        cx.set_global(VoiceLock(Arc::downgrade(&token)));
        Some(VoiceLease(token))
    }

    /// Whether some editor records right now.
    pub fn busy(cx: &gpui::App) -> bool {
        cx.try_global::<VoiceLock>()
            .is_some_and(|lock| lock.0.strong_count() > 0)
    }
}

impl VoiceLease {
    /// Frees the microphone and tells editors observing [`VoiceLock`].
    pub fn release(self, cx: &mut gpui::App) {
        drop(self);
        cx.set_global(VoiceLock::default());
    }
}
