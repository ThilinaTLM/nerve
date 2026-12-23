//! No audio output in a browser yet. The API of `audio.rs` that read aloud
//! uses; opening the output fails.

use std::sync::mpsc::{Sender, channel};

pub struct PcmFeed;

pub fn unbounded_mono(_sample_rate: u32) -> (Sender<Vec<f32>>, PcmFeed) {
    (channel().0, PcmFeed)
}

pub enum AudioOutput {}

impl AudioOutput {
    pub fn open_device() -> Result<Self, String> {
        Err("Audio isn't available in the browser yet".into())
    }

    pub fn start(&mut self, _feed: PcmFeed, _at: f64, _paused: bool) {
        match *self {}
    }

    pub fn position(&self) -> f64 {
        match *self {}
    }

    pub fn finished(&self) -> bool {
        match *self {}
    }

    pub fn set_paused(&mut self, _paused: bool) {
        match *self {}
    }
}
