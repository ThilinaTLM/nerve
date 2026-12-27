//! Audio output in a browser, for read aloud: the API of `audio.rs` that it
//! uses, over Web Audio. Chunks are scheduled one after another; the audio
//! context's clock is the playback position.
//!
//! JavaScript values cannot cross threads, so [`AudioOutput`] is a number and
//! the nodes live in a table of the one thread.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use crate::browser::context::audio_context;

pub struct PcmFeed {
    rx: Receiver<Vec<f32>>,
    sample_rate: u32,
}

pub fn unbounded_mono(sample_rate: u32) -> (Sender<Vec<f32>>, PcmFeed) {
    let (tx, rx) = channel();
    (tx, PcmFeed { rx, sample_rate })
}

/// A scheduled chunk, in the context's seconds.
struct Scheduled {
    node: web_sys::AudioBufferSourceNode,
    start: f64,
    length: f64,
}

struct Playing {
    context: web_sys::AudioContext,
    feed: PcmFeed,
    chunks: Vec<Scheduled>,
    /// Where the next chunk starts.
    next: f64,
    /// Seconds of chunks that ended and were dropped from `chunks`.
    played: f64,
    base: f64,
    paused: bool,
    /// The feed was closed.
    closed: bool,
}

impl Playing {
    /// Schedules what arrived and drops what was played.
    fn pump(&mut self) {
        let now = self.context.current_time();
        loop {
            match self.feed.rx.try_recv() {
                Ok(samples) => self.schedule(&samples, now),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    break;
                }
            }
        }
        let mut ended = 0.0;
        self.chunks.retain(|chunk| {
            let done = chunk.start + chunk.length <= now;
            if done {
                ended += chunk.length;
            }
            !done
        });
        self.played += ended;
    }

    fn schedule(&mut self, samples: &[f32], now: f64) {
        if samples.is_empty() {
            return;
        }
        let rate = self.feed.sample_rate as f32;
        let Ok(buffer) = self.context.create_buffer(1, samples.len() as u32, rate) else {
            return;
        };
        if buffer.copy_to_channel(samples, 0).is_err() {
            return;
        }
        let Ok(node) = self.context.create_buffer_source() else {
            return;
        };
        node.set_buffer(Some(&buffer));
        if node
            .connect_with_audio_node(&self.context.destination())
            .is_err()
        {
            return;
        }
        // A starved feed leaves a gap that is not counted.
        let start = self.next.max(now);
        if node.start_with_when(start).is_err() {
            return;
        }
        let length = buffer.duration();
        self.next = start + length;
        self.chunks.push(Scheduled {
            node,
            start,
            length,
        });
    }

    fn position(&self) -> f64 {
        let now = self.context.current_time();
        let current: f64 = self
            .chunks
            .iter()
            .map(|c| (now - c.start).clamp(0.0, c.length))
            .sum();
        self.base + self.played + current
    }

    fn silence(&mut self) {
        for chunk in self.chunks.drain(..) {
            #[allow(deprecated)]
            let _ = chunk.node.stop();
        }
        // The context is shared with the alert tones: leave it running.
        if self.paused {
            let _ = self.context.resume();
        }
    }
}

thread_local! {
    static OUTPUTS: RefCell<HashMap<u32, Playing>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u32> = const { Cell::new(0) };
}

pub struct AudioOutput {
    id: u32,
}

impl AudioOutput {
    pub fn open_device() -> Result<Self, String> {
        audio_context()?;
        let id = NEXT.get().wrapping_add(1);
        NEXT.set(id);
        Ok(Self { id })
    }

    pub fn start(&mut self, feed: PcmFeed, at: f64, paused: bool) {
        let Ok(context) = audio_context() else {
            return;
        };
        if paused {
            let _ = context.suspend();
        }
        let playing = Playing {
            next: context.current_time(),
            context,
            feed,
            chunks: Vec::new(),
            played: 0.0,
            base: at,
            paused,
            closed: false,
        };
        OUTPUTS.with_borrow_mut(|all| {
            if let Some(mut old) = all.insert(self.id, playing) {
                old.silence();
            }
        });
    }

    fn with<T>(&self, run: impl FnOnce(&mut Playing) -> T) -> Option<T> {
        OUTPUTS.with_borrow_mut(|all| all.get_mut(&self.id).map(run))
    }

    pub fn position(&self) -> f64 {
        self.with(|p| {
            p.pump();
            p.position()
        })
        .unwrap_or(0.0)
    }

    /// The feed ran dry and everything in it has been played.
    pub fn finished(&self) -> bool {
        self.with(|p| {
            p.pump();
            p.closed && p.chunks.is_empty()
        })
        .unwrap_or(false)
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.with(|p| {
            p.paused = paused;
            let _ = if paused {
                p.context.suspend()
            } else {
                p.context.resume()
            };
        });
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        let id = self.id;
        OUTPUTS.with_borrow_mut(|all| {
            if let Some(mut playing) = all.remove(&id) {
                playing.silence();
            }
        });
    }
}
