//! No microphone in a browser yet; `capabilities().dictation` hides its
//! controls.

use std::time::Duration;

use anyhow::{Result, bail};

use super::Recording;

pub enum VoiceRecorder {}

impl VoiceRecorder {
    pub fn start() -> Result<Self> {
        bail!("dictation isn't available in the browser yet")
    }

    pub fn level(&self) -> f32 {
        match *self {}
    }

    pub fn elapsed(&self) -> Duration {
        match *self {}
    }

    pub fn is_capped(&self) -> bool {
        match *self {}
    }

    pub fn stop(self) -> Result<Recording> {
        match self {}
    }

    pub fn cancel(self) {
        match self {}
    }
}
