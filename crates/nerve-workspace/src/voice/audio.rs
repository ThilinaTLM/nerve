//! Checks of an uploaded clip that every model shares, and the WAV format.

use nerve_compat::text;

use crate::ServiceError;

const MAX_AUDIO_BYTES: usize = 25 * 1024 * 1024;
const MAX_DURATION_MS: f64 = 8.0 * 60.0 * 1000.0;
pub const DICTATION_SAMPLE_RATE: u32 = 16_000;

/// An upload that passed the size, type and duration checks.
#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    pub data: Vec<u8>,
    pub mime_type: &'static str,
    pub extension: &'static str,
    pub duration_ms: f64,
}

fn format_of(mime_type: &str) -> Option<(&'static str, &'static str)> {
    let essence = mime_type.split(';').next().unwrap_or_default();
    Some(match text::to_lower_case(text::trim(essence)).as_str() {
        "audio/webm" => ("audio/webm", "webm"),
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" => ("audio/mp4", "mp4"),
        "audio/wav" | "audio/wave" | "audio/x-wav" => ("audio/wav", "wav"),
        "audio/mpeg" | "audio/x-mpeg" => ("audio/mpeg", "mp3"),
        "audio/mp3" => ("audio/mp3", "mp3"),
        "audio/mpga" => ("audio/mpga", "mpga"),
        "audio/ogg" | "audio/oga" => ("audio/ogg", "ogg"),
        "audio/flac" | "audio/x-flac" => ("audio/flac", "flac"),
        _ => return None,
    })
}

pub fn validate(
    data: Vec<u8>,
    mime_type: &str,
    duration_ms: Option<f64>,
) -> Result<Audio, ServiceError> {
    if data.is_empty() {
        return Err(ServiceError::new(
            400,
            "EMPTY_AUDIO",
            "Audio upload is empty.",
        ));
    }
    if data.len() > MAX_AUDIO_BYTES {
        return Err(ServiceError::new(
            413,
            "AUDIO_TOO_LARGE",
            "Audio upload is larger than the 25 MB transcription limit.",
        ));
    }
    let Some((mime, extension)) = format_of(mime_type) else {
        let given = if mime_type.is_empty() {
            "unknown"
        } else {
            mime_type
        };
        return Err(ServiceError::new(
            400,
            "UNSUPPORTED_AUDIO_TYPE",
            format!("Unsupported audio MIME type: {given}."),
        ));
    };
    // A WAV states its own length; the client's figure and the size estimate are only
    // for other formats.
    let duration_ms = (extension == "wav")
        .then(|| wav_duration_ms(&data))
        .flatten()
        .or(duration_ms)
        .unwrap_or_else(|| (data.len() as f64 * 1000.0 / 50_000.0).round().max(1.0));
    if duration_ms > MAX_DURATION_MS {
        return Err(ServiceError::new(
            413,
            "AUDIO_DURATION_TOO_LONG",
            "Audio recordings are limited to 8 minutes.",
        ));
    }
    Ok(Audio {
        data,
        mime_type: mime,
        extension,
        duration_ms,
    })
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2)
        .map_or(0, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from(u16_at(data, at)) | (u32::from(u16_at(data, at + 2)) << 16)
}

/// The chunks of a RIFF WAVE file: id, declared size and the offset of the body.
fn chunks(data: &[u8]) -> Option<impl Iterator<Item = (&[u8], u32, usize)>> {
    if data.get(..4) != Some(b"RIFF") || data.get(8..12) != Some(b"WAVE") {
        return None;
    }
    let mut offset = 12_usize;
    Some(std::iter::from_fn(move || {
        let id = data.get(offset..offset + 4)?;
        data.get(offset..offset + 8)?;
        let declared = u32_at(data, offset + 4);
        let start = offset + 8;
        offset = start.saturating_add(declared as usize + (declared % 2) as usize);
        Some((id, declared, start))
    }))
}

/// A streamed recording may declare 0 or `0xFFFFFFFF`: take what is there.
fn body(data: &[u8], declared: u32, start: usize) -> &[u8] {
    let available = data.len().saturating_sub(start);
    let length = match declared as usize {
        0 => available,
        declared => declared.min(available),
    };
    data.get(start..start + length).unwrap_or_default()
}

/// The samples of a 16 kHz mono PCM16 WAV file, what the clients record. Other layouts
/// are rejected rather than resampled.
pub fn parse_wav_pcm16(data: &[u8]) -> Result<Vec<i16>, ServiceError> {
    let invalid = |message: &str| ServiceError::new(400, "UNSUPPORTED_AUDIO_FORMAT", message);
    let chunks = chunks(data).ok_or_else(|| invalid("Local dictation needs a WAV recording."))?;
    let mut format_seen = false;
    for (id, declared, start) in chunks {
        if id == b"fmt " {
            if declared < 16 || start + 16 > data.len() {
                return Err(invalid("The WAV header is damaged."));
            }
            if u16_at(data, start) != 1
                || u16_at(data, start + 2) != 1
                || u32_at(data, start + 4) != DICTATION_SAMPLE_RATE
                || u16_at(data, start + 14) != 16
            {
                return Err(invalid(
                    "Local dictation needs 16 kHz mono 16-bit WAV audio.",
                ));
            }
            format_seen = true;
        } else if id == b"data" {
            if !format_seen {
                return Err(invalid("The WAV header is damaged."));
            }
            let (samples, _) = body(data, declared, start).as_chunks::<2>();
            return Ok(samples
                .iter()
                .map(|pair| i16::from_le_bytes(*pair))
                .collect());
        }
    }
    Err(invalid("The WAV file has no audio data."))
}

/// The exact duration from the header's byte rate and the data size, for any layout.
pub fn wav_duration_ms(data: &[u8]) -> Option<f64> {
    let mut byte_rate = 0;
    for (id, declared, start) in chunks(data)? {
        if id == b"fmt " && start + 16 <= data.len() {
            byte_rate = u32_at(data, start + 8);
        } else if id == b"data" {
            if byte_rate == 0 {
                return None;
            }
            let bytes = body(data, declared, start).len();
            return Some(bytes as f64 * 1000.0 / f64::from(byte_rate));
        }
    }
    None
}
