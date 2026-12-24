//! What every recorder hands over: 16 kHz mono 16-bit PCM WAV, as the web
//! recorder makes it (`wav-recorder.ts`).

use std::time::Duration;

use super::Recording;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
/// The daemon rejects dictation longer than this.
pub const MAX_DURATION: Duration = Duration::from_secs(8 * 60);

/// Sound is looked for in windows of this length.
const WINDOW: Duration = Duration::from_millis(20);
/// The loudness (RMS) of a window with sound in it: -45 dBFS.
const LOUD: f32 = 0.005_623;
/// Shorter sounds are clicks.
const MIN_RUN: Duration = Duration::from_millis(60);
/// With less sound than this in all, nothing was said.
const MIN_SOUND: Duration = Duration::from_millis(300);
/// Kept around the sound.
const PADDING: Duration = Duration::from_millis(200);

/// The recording of mono `samples` captured at `sample_rate`, without the
/// silence around it. `None` when it is too quiet to hold speech: a model
/// would fail on it, or make words up.
pub fn finish(samples: &[f32], sample_rate: u32) -> Option<Recording> {
    let heard = trim_silence(samples, sample_rate)?;
    let mut mono = resample_linear(heard, sample_rate, TARGET_SAMPLE_RATE);
    mono.truncate((MAX_DURATION.as_secs() as usize) * TARGET_SAMPLE_RATE as usize);
    let duration = Duration::from_secs_f64(mono.len() as f64 / f64::from(TARGET_SAMPLE_RATE));
    Some(Recording {
        wav: encode_wav(&mono, TARGET_SAMPLE_RATE),
        duration,
    })
}

/// From the first sound to the last, pauses included (same limits as the
/// web's `audio-trimming.ts`).
fn trim_silence(samples: &[f32], sample_rate: u32) -> Option<&[f32]> {
    let count = |time: Duration| (time.as_secs_f64() * f64::from(sample_rate)).round() as usize;
    let window = count(WINDOW).max(1);
    let mut sound: Option<(usize, usize)> = None;
    let mut total = 0;
    let mut run: Option<usize> = None;
    let mut end_run = |start: Option<usize>, end: usize| {
        let Some(start) = start.filter(|start| end - start >= count(MIN_RUN)) else {
            return;
        };
        total += end - start;
        sound = Some((sound.map_or(start, |(first, _)| first), end));
    };
    for (ix, part) in samples.chunks(window).enumerate() {
        let power = part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32;
        if power >= LOUD * LOUD {
            run.get_or_insert(ix * window);
        } else {
            end_run(run.take(), ix * window);
        }
    }
    end_run(run, samples.len());
    let (first, last) = sound.filter(|_| total >= count(MIN_SOUND))?;
    let from = first.saturating_sub(count(PADDING));
    let to = (last + count(PADDING)).min(samples.len());
    Some(&samples[from..to])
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

#[cfg(test)]
#[path = "tests/wav.rs"]
mod tests;
