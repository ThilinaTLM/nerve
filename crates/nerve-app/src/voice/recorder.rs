//! Microphone capture for dictation.
//!
//! Records the default input device on a dedicated thread (cpal streams are
//! not `Send`) and downmixes to mono; `wav.rs` makes the file. A browser has its
//! own recorder (`browser.rs`).
//!
//! Opening a microphone can take seconds (Windows, Bluetooth headsets), so
//! [`VoiceRecorder::start`] returns before it is open, as in a browser:
//! [`VoiceRecorder::elapsed`] stays zero until sound arrives, and a failure
//! ends the recording by itself ([`VoiceRecorder::has_ended`]).
//!
//! ```ignore
//! let recorder = VoiceRecorder::start()?;      // the mic is opening
//! let level = recorder.level();                // 0.0..=1.0, poll for a pulse
//! let rec = recorder.stop()?;                  // Recording { wav, duration }
//! let text = nerve_client::transcribe(&target, rec.wav, rec.duration)?;
//! ```

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use super::Recording;
use super::wav::{self, MAX_DURATION};
use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, Sample, SampleFormat};

#[derive(Default)]
struct Shared {
    /// Mono samples at the device rate.
    samples: Mutex<Vec<f32>>,
    /// The device rate; 0 until the microphone is open.
    sample_rate: AtomicU32,
    /// Latest peak level as `f32` bits.
    level: AtomicU32,
    /// Set when the 8 minute cap is hit.
    capped: AtomicBool,
    /// How often the system lost a moment of sound.
    dropouts: AtomicU32,
    /// Why the microphone did not open or stopped working.
    failed: Mutex<Option<String>>,
}

impl Shared {
    fn fail(&self, error: String) {
        tracing::warn!("{error}");
        if let Ok(mut failed) = self.failed.lock() {
            failed.get_or_insert(error);
        }
    }

    /// Takes an error of the running stream. Runs on the audio thread.
    fn stream_error(&self, error: &cpal::Error) {
        match error.kind() {
            // The stream goes on after these. A gap of some milliseconds is
            // no reason to lose what the user said.
            ErrorKind::Xrun => {
                self.dropouts.fetch_add(1, Ordering::Relaxed);
            }
            ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {
                tracing::debug!("microphone: {error}");
            }
            _ => self.fail(format!("microphone error: {error}")),
        }
    }
}

pub struct VoiceRecorder {
    shared: Arc<Shared>,
    /// Dropping it makes the audio thread close the microphone. Nothing waits
    /// for that, because the thread may still be opening it.
    _open: mpsc::Sender<()>,
}

impl VoiceRecorder {
    /// Starts opening the default input device, which then captures.
    pub fn start() -> Result<Self> {
        let shared = Arc::new(Shared::default());
        let (open, closed) = mpsc::channel::<()>();
        let thread_shared = shared.clone();
        std::thread::Builder::new()
            .name("nerve-voice".into())
            .spawn(move || {
                let stream = match open_stream(&thread_shared) {
                    Ok(stream) => stream,
                    Err(error) => {
                        thread_shared.fail(format!("could not start the microphone: {error:#}"));
                        return;
                    }
                };
                // Returns once the recorder is dropped.
                let _ = closed.recv();
                drop(stream);
                let dropouts = thread_shared.dropouts.load(Ordering::Relaxed);
                if dropouts > 0 {
                    tracing::warn!(dropouts, "the system lost some of the microphone's sound");
                }
            })
            .context("starting the audio thread")?;
        Ok(Self {
            shared,
            _open: open,
        })
    }

    /// Recent input peak, `0.0..=1.0` (updated per audio callback).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    /// Time recorded so far; zero while the microphone is opening.
    pub fn elapsed(&self) -> Duration {
        let rate = self.shared.sample_rate.load(Ordering::Relaxed);
        if rate == 0 {
            return Duration::ZERO;
        }
        let n = self.shared.samples.lock().map_or(0, |s| s.len());
        Duration::from_secs_f64(n as f64 / f64::from(rate))
    }

    /// Capture ended by itself, at the 8 minute cap or with an error; call
    /// [`stop`](Self::stop).
    pub fn has_ended(&self) -> bool {
        self.shared.capped.load(Ordering::Relaxed)
            || self.shared.failed.lock().is_ok_and(|f| f.is_some())
    }

    /// Ends capture and encodes the WAV; `None` without speech in it. Errors
    /// if the device failed.
    pub fn stop(self) -> Result<Option<Recording>> {
        if let Some(error) = self.shared.failed.lock().ok().and_then(|f| f.clone()) {
            bail!("{error}");
        }
        let samples = std::mem::take(
            &mut *self
                .shared
                .samples
                .lock()
                .map_err(|_| anyhow!("poisoned"))?,
        );
        if samples.is_empty() {
            return Ok(None);
        }
        let rate = self.shared.sample_rate.load(Ordering::Relaxed);
        Ok(wav::finish(&samples, rate))
    }

    /// Discards the recording.
    pub fn cancel(self) {}
}

fn open_stream(shared: &Arc<Shared>) -> Result<cpal::Stream> {
    let device = cpal::default_host()
        .default_input_device()
        .context("no microphone found")?;
    let config = device
        .default_input_config()
        .context("the microphone has no usable configuration")?;
    let rate: u32 = config.sample_rate();
    let channels = usize::from(config.channels());
    let cap = MAX_DURATION.as_secs() as usize * rate as usize;
    let format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();
    shared.sample_rate.store(rate, Ordering::Relaxed);

    macro_rules! build {
        ($t:ty) => {{
            let data_shared = shared.clone();
            let error_shared = shared.clone();
            device.build_input_stream(
                stream_config,
                move |data: &[$t], _: &_| push_frames(&data_shared, data, channels, cap),
                move |error| error_shared.stream_error(&error),
                None,
            )
        }};
    }
    let stream = match format {
        SampleFormat::F32 => build!(f32),
        SampleFormat::I16 => build!(i16),
        SampleFormat::I32 => build!(i32),
        SampleFormat::I8 => build!(i8),
        SampleFormat::U8 => build!(u8),
        SampleFormat::U16 => build!(u16),
        SampleFormat::F64 => build!(f64),
        other => bail!("unsupported microphone sample format {other}"),
    }
    .context("opening the microphone (check the system's microphone permission)")?;
    stream.play().context("starting the microphone")?;
    Ok(stream)
}

fn push_frames<T>(shared: &Shared, data: &[T], channels: usize, cap: usize)
where
    T: Sample,
    f32: FromSample<T>,
{
    let mut peak = 0f32;
    let Ok(mut samples) = shared.samples.try_lock() else {
        return;
    };
    for frame in data.chunks_exact(channels.max(1)) {
        if samples.len() >= cap {
            shared.capped.store(true, Ordering::Relaxed);
            break;
        }
        let mono = frame.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / frame.len() as f32;
        peak = peak.max(mono.abs());
        samples.push(mono);
    }
    shared
        .level
        .store(peak.min(1.0).to_bits(), Ordering::Relaxed);
}

#[cfg(test)]
#[path = "tests/recorder.rs"]
mod tests;
