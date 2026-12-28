//! Audio output shared by media playback and read aloud.
//!
//! Decoded audio on its way to the speakers: a bounded feed of interleaved
//! `f32` chunks, the `rodio` source that plays it, and the output that owns
//! the device. The number of frames the output has taken from the feed is
//! the audio clock.

use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::source::Source;
use rodio::stream::{DeviceSinkBuilder, MixerDeviceSink};
use rodio::{ChannelCount, Player, SampleRate};

/// Chunks the decoder may run ahead of the output. Small, so pausing and
/// seeking react quickly and a stalled output stalls the decoder.
const FEED_CHUNKS: usize = 24;

/// The sending half, owned by a decoder thread.
pub type PcmSender = SyncSender<Vec<f32>>;

pub struct PcmFeed {
    pub rx: Receiver<Vec<f32>>,
    pub channels: u16,
    pub sample_rate: u32,
}

pub fn pcm_channel(channels: u16, sample_rate: u32) -> (PcmSender, PcmFeed) {
    let (tx, rx) = sync_channel(FEED_CHUNKS);
    (
        tx,
        PcmFeed {
            rx,
            channels,
            sample_rate,
        },
    )
}

/// A mono feed that never blocks its sender, for audio that arrives in short
/// pieces the sender requests itself (read aloud).
pub fn unbounded_mono(sample_rate: u32) -> (Sender<Vec<f32>>, PcmFeed) {
    let (tx, rx) = channel();
    (
        tx,
        PcmFeed {
            rx,
            channels: 1,
            sample_rate,
        },
    )
}

/// Frames pulled from the feed, shared with the clock.
type Consumed = Arc<AtomicU64>;

struct PcmSource {
    rx: Receiver<Vec<f32>>,
    chunk: Vec<f32>,
    at: usize,
    channels: u16,
    sample_rate: u32,
    consumed: Consumed,
    /// Samples handed out in the current frame, to count whole frames.
    in_frame: u16,
    /// Waiting for the decoder: silence is played and nothing is counted.
    starved: bool,
}

impl Iterator for PcmSource {
    type Item = rodio::Sample;

    fn next(&mut self) -> Option<Self::Item> {
        if self.at >= self.chunk.len() {
            match self.rx.try_recv() {
                Ok(next) => {
                    self.chunk = next;
                    self.at = 0;
                    self.starved = false;
                    if self.chunk.is_empty() {
                        return self.next();
                    }
                }
                Err(TryRecvError::Empty) => {
                    self.starved = true;
                    return Some(0.);
                }
                Err(TryRecvError::Disconnected) => return None,
            }
        }
        let sample = self.chunk[self.at];
        self.at += 1;
        self.in_frame += 1;
        if self.in_frame == self.channels {
            self.in_frame = 0;
            self.consumed.fetch_add(1, Ordering::Relaxed);
        }
        Some(sample as rodio::Sample)
    }
}

impl Source for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        NonZero::new(self.channels.max(1)).expect("non-zero")
    }

    fn sample_rate(&self) -> SampleRate {
        NonZero::new(self.sample_rate.max(1)).expect("non-zero")
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// A stand-in for the device when the machine has none (CI, a bare X
/// server): a thread takes samples from the source at real time, so the
/// clock, seeking and the decoders behave as with a speaker.
struct NullPlayer {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    speed: Arc<Mutex<f32>>,
}

impl NullPlayer {
    fn start(mut source: PcmSource, paused: bool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(paused));
        let speed = Arc::new(Mutex::new(1.0f32));
        let (stop2, paused2, speed2) = (stop.clone(), paused.clone(), speed.clone());
        std::thread::spawn(move || {
            const TICK: Duration = Duration::from_millis(10);
            let mut owed = 0.0f64;
            while !stop2.load(Ordering::Relaxed) {
                std::thread::sleep(TICK);
                if paused2.load(Ordering::Relaxed) {
                    continue;
                }
                let speed = *speed2.lock().unwrap();
                owed += TICK.as_secs_f64() * source.sample_rate as f64 * speed as f64;
                let samples = owed as usize * source.channels as usize;
                owed -= owed.floor();
                for _ in 0..samples {
                    if source.next().is_none() {
                        stop2.store(true, Ordering::Relaxed);
                        return;
                    }
                }
            }
        });
        Self {
            stop,
            paused,
            speed,
        }
    }
}

impl Drop for NullPlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

enum Sink {
    Device(Player),
    Null(NullPlayer),
}

/// The audio device (or its stand-in) plus the current playback. One per
/// open media view.
pub struct AudioOutput {
    device: Option<MixerDeviceSink>,
    sink: Option<Sink>,
    consumed: Consumed,
    sample_rate: u32,
    base: f64,
    volume: f32,
    muted: bool,
    speed: f32,
    paused: bool,
    ended: Arc<AtomicBool>,
}

impl AudioOutput {
    /// Opens the default output device; without one, falls back to the
    /// real-time stand-in ([`AudioOutput::has_device`] tells which).
    pub fn open() -> Self {
        Self::open_device().unwrap_or_else(|e| {
            tracing::warn!("no audio output ({e}); playing silently on the system clock");
            Self::silent()
        })
    }

    /// Opens the default output device, or says why it cannot.
    pub fn open_device() -> Result<Self, String> {
        let mut device = DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
        device.log_on_drop(false);
        Ok(Self {
            device: Some(device),
            ..Self::silent()
        })
    }

    /// The real-time stand-in, without a device.
    pub fn silent() -> Self {
        Self {
            device: None,
            sink: None,
            consumed: Arc::new(AtomicU64::new(0)),
            sample_rate: 48_000,
            base: 0.,
            volume: 1.,
            muted: false,
            speed: 1.,
            paused: true,
            ended: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn has_device(&self) -> bool {
        self.device.is_some()
    }

    /// Replaces the playback with `feed`, whose first frame is media time
    /// `at` seconds. Starts paused or playing as `paused` says.
    pub fn start(&mut self, feed: PcmFeed, at: f64, paused: bool) {
        self.sink = None;
        self.consumed = Arc::new(AtomicU64::new(0));
        self.ended = Arc::new(AtomicBool::new(false));
        self.sample_rate = feed.sample_rate;
        self.base = at;
        self.paused = paused;
        let source = PcmSource {
            rx: feed.rx,
            chunk: Vec::new(),
            at: 0,
            channels: feed.channels.max(1),
            sample_rate: feed.sample_rate,
            consumed: self.consumed.clone(),
            in_frame: 0,
            starved: false,
        };
        let sink = match &self.device {
            Some(device) => {
                let player = Player::connect_new(device.mixer());
                if paused {
                    player.pause();
                }
                player.set_volume(self.effective_volume());
                player.set_speed(self.speed);
                player.append(EndNotice {
                    inner: source,
                    ended: self.ended.clone(),
                });
                Sink::Device(player)
            }
            None => {
                let null = NullPlayer::start(source, paused);
                *null.speed.lock().unwrap() = self.speed;
                Sink::Null(null)
            }
        };
        self.sink = Some(sink);
    }

    /// Media time of the audio being played, in seconds.
    pub fn position(&self) -> f64 {
        self.base + self.consumed.load(Ordering::Relaxed) as f64 / self.sample_rate as f64
    }

    /// The feed ran dry and everything in it has been played.
    pub fn finished(&self) -> bool {
        match &self.sink {
            Some(Sink::Device(player)) => player.empty(),
            Some(Sink::Null(null)) => null.stop.load(Ordering::Relaxed),
            None => false,
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        match &self.sink {
            Some(Sink::Device(p)) if paused => p.pause(),
            Some(Sink::Device(p)) => p.play(),
            Some(Sink::Null(n)) => n.paused.store(paused, Ordering::Relaxed),
            None => {}
        }
    }

    fn effective_volume(&self) -> f32 {
        if self.muted { 0. } else { self.volume }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0., 1.);
        self.apply_volume();
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.apply_volume();
    }

    fn apply_volume(&self) {
        if let Some(Sink::Device(p)) = &self.sink {
            p.set_volume(self.effective_volume());
        }
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
        match &self.sink {
            Some(Sink::Device(p)) => p.set_speed(speed),
            Some(Sink::Null(n)) => *n.speed.lock().unwrap() = speed,
            None => {}
        }
    }

    pub fn stop(&mut self) {
        self.sink = None;
    }
}

/// Marks the end of a source (rodio drops it when exhausted).
struct EndNotice {
    inner: PcmSource,
    ended: Arc<AtomicBool>,
}

impl Iterator for EndNotice {
    type Item = rodio::Sample;
    fn next(&mut self) -> Option<Self::Item> {
        let next = self.inner.next();
        if next.is_none() {
            self.ended.store(true, Ordering::Relaxed);
        }
        next
    }
}

impl Source for EndNotice {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
