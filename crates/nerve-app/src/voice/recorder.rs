//! Microphone capture for dictation.
//!
//! Records the default input device on a dedicated thread (cpal streams are
//! not `Send`) and downmixes to mono; `wav.rs` makes the file. A browser has its
//! own recorder (`browser.rs`). Executor-agnostic: call
//! [`VoiceRecorder::stop`] from any thread, then `nerve_client::transcribe`
//! on a background executor.
//!
//! ```ignore
//! let recorder = VoiceRecorder::start()?;      // mic is live
//! let level = recorder.level();                // 0.0..=1.0, poll for a pulse
//! let rec = recorder.stop()?;                  // Recording { wav, duration }
//! let text = nerve_client::transcribe(&target, rec.wav, rec.duration)?;
//! ```

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use super::Recording;
use super::wav::{self, MAX_DURATION};
use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat};

struct Shared {
    /// Mono samples at the device rate.
    samples: Mutex<Vec<f32>>,
    /// Latest peak level as `f32` bits.
    level: AtomicU32,
    /// Set when the 8 minute cap is hit.
    capped: AtomicBool,
    /// Set when the stream reported a fatal error.
    failed: Mutex<Option<String>>,
}

pub struct VoiceRecorder {
    shared: Arc<Shared>,
    sample_rate: u32,
    stop_tx: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl VoiceRecorder {
    /// Opens the default input device and starts capturing.
    pub fn start() -> Result<Self> {
        let shared = Arc::new(Shared {
            samples: Mutex::new(Vec::new()),
            level: AtomicU32::new(0),
            capped: AtomicBool::new(false),
            failed: Mutex::new(None),
        });
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32>>();
        let thread_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("nerve-voice".into())
            .spawn(move || match open_stream(thread_shared) {
                Ok((stream, rate)) => {
                    let _ = ready_tx.send(Ok(rate));
                    // Dropping `stream` ends capture.
                    let _ = stop_rx.recv();
                    drop(stream);
                }
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                }
            })
            .context("starting the audio thread")?;
        let sample_rate = ready_rx
            .recv()
            .map_err(|_| anyhow!("the audio thread exited unexpectedly"))??;
        Ok(Self {
            shared,
            sample_rate,
            stop_tx,
            thread: Some(thread),
        })
    }

    /// Recent input peak, `0.0..=1.0` (updated per audio callback).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    /// Time recorded so far.
    pub fn elapsed(&self) -> Duration {
        let n = self.shared.samples.lock().map_or(0, |s| s.len());
        Duration::from_secs_f64(n as f64 / f64::from(self.sample_rate))
    }

    /// Capture ended by itself, at the 8 minute cap or with an error; call
    /// [`stop`](Self::stop).
    pub fn has_ended(&self) -> bool {
        self.shared.capped.load(Ordering::Relaxed)
            || self.shared.failed.lock().is_ok_and(|f| f.is_some())
    }

    /// Ends capture and encodes the WAV; `None` without speech in it. Errors
    /// if the device failed.
    pub fn stop(mut self) -> Result<Option<Recording>> {
        self.shutdown();
        if let Some(error) = self.shared.failed.lock().ok().and_then(|f| f.clone()) {
            bail!("microphone error: {error}");
        }
        let samples = std::mem::take(
            &mut *self
                .shared
                .samples
                .lock()
                .map_err(|_| anyhow!("poisoned"))?,
        );
        Ok(wav::finish(&samples, self.sample_rate))
    }

    /// Discards the recording.
    pub fn cancel(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let _ = self.stop_tx.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for VoiceRecorder {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn open_stream(shared: Arc<Shared>) -> Result<(cpal::Stream, u32)> {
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

    macro_rules! build {
        ($t:ty) => {{
            let data_shared = shared.clone();
            let error_shared = shared.clone();
            device.build_input_stream(
                stream_config,
                move |data: &[$t], _: &_| push_frames(&data_shared, data, channels, cap),
                move |error| {
                    tracing::warn!("microphone stream error: {error}");
                    if let Ok(mut failed) = error_shared.failed.lock() {
                        failed.get_or_insert_with(|| error.to_string());
                    }
                },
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
    Ok((stream, rate))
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
