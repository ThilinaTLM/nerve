//! Microphone capture for dictation.
//!
//! Records the default input device on a dedicated thread (cpal streams are
//! not `Send`), downmixes to mono, resamples to 16 kHz and encodes a 16-bit PCM
//! WAV, matching the web recorder (`wav-recorder.ts`). Executor-agnostic: call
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
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
/// The daemon rejects dictation longer than this.
pub const MAX_DURATION: Duration = Duration::from_secs(8 * 60);

/// A finished recording: a 16 kHz mono 16-bit PCM WAV file.
pub struct Recording {
    pub wav: Vec<u8>,
    pub duration: Duration,
}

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

    /// True once the 8 minute cap stopped further capture; call [`stop`](Self::stop).
    pub fn is_capped(&self) -> bool {
        self.shared.capped.load(Ordering::Relaxed)
    }

    /// Ends capture and encodes the WAV. Errors if the device failed or
    /// nothing was captured.
    pub fn stop(mut self) -> Result<Recording> {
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
        if samples.is_empty() {
            bail!("no audio was captured");
        }
        let mut mono = resample_linear(&samples, self.sample_rate, TARGET_SAMPLE_RATE);
        mono.truncate((MAX_DURATION.as_secs() as usize) * TARGET_SAMPLE_RATE as usize);
        let duration = Duration::from_secs_f64(mono.len() as f64 / f64::from(TARGET_SAMPLE_RATE));
        Ok(Recording {
            wav: encode_wav(&mono, TARGET_SAMPLE_RATE),
            duration,
        })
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
                    log::warn!("microphone stream error: {error}");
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

/// Linear-interpolation resampler (same algorithm as the web recorder).
pub fn resample_linear(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() {
        return samples.to_vec();
    }
    let out_len = ((samples.len() as f64 * f64::from(to)) / f64::from(from)).round() as usize;
    let scale = f64::from(from) / f64::from(to);
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * scale;
            let left = (pos.floor() as usize).min(samples.len() - 1);
            let right = (left + 1).min(samples.len() - 1);
            let w = (pos - left as f64) as f32;
            samples[left] * (1.0 - w) + samples[right] * w
        })
        .collect()
}

fn to_i16(sample: f32) -> i16 {
    let s = sample.clamp(-1.0, 1.0);
    if s < 0.0 {
        (s * 32768.0).round() as i16
    } else {
        (s * 32767.0).round() as i16
    }
}

/// Mono 16-bit PCM WAV.
pub fn encode_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&to_i16(s).to_le_bytes());
    }
    out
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

#[cfg(test)]
#[path = "tests/voice.rs"]
mod tests;
