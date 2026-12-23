//! What every recorder hands over: 16 kHz mono 16-bit PCM WAV, as the web
//! recorder makes it (`wav-recorder.ts`).

use std::time::Duration;

use anyhow::{Result, bail};

use super::Recording;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
/// The daemon rejects dictation longer than this.
pub const MAX_DURATION: Duration = Duration::from_secs(8 * 60);

/// The recording of mono `samples` captured at `sample_rate`.
pub fn finish(samples: &[f32], sample_rate: u32) -> Result<Recording> {
    if samples.is_empty() {
        bail!("no audio was captured");
    }
    let mut mono = resample_linear(samples, sample_rate, TARGET_SAMPLE_RATE);
    mono.truncate((MAX_DURATION.as_secs() as usize) * TARGET_SAMPLE_RATE as usize);
    let duration = Duration::from_secs_f64(mono.len() as f64 / f64::from(TARGET_SAMPLE_RATE));
    Ok(Recording {
        wav: encode_wav(&mono, TARGET_SAMPLE_RATE),
        duration,
    })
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
