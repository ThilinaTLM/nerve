//! The body of `POST /api/speech/synthesize`
//! (`application/vnd.nerve.speech-stream`): frames of
//! `[type: u8][length: u32 little-endian][payload]`.
//!
//! A header comes first, then per sentence an optional mark and its PCM, then
//! an end frame, or one error frame after which the body ends.

use serde::Serialize;

use crate::{SpeechStreamError, SpeechStreamHeader};

pub const SPEECH_STREAM_CONTENT_TYPE: &str = "application/vnd.nerve.speech-stream";
/// Largest payload a decoder accepts.
pub const SPEECH_FRAME_MAX_BYTES: usize = 16 * 1024 * 1024;

const FRAME_HEADER_BYTES: usize = 5;
const HEADER: u8 = 1;
const PCM: u8 = 2;
const ERROR: u8 = 3;
const END: u8 = 4;
const MARK: u8 = 5;

/// Mark offsets are UTF-16 units of the request text.
#[derive(Clone, Debug, PartialEq)]
pub enum SpeechFrame {
    Header { sample_rate: u32 },
    Mark { start: u32, end: u32 },
    Pcm(Vec<i16>),
    Error { code: String, message: String },
    End,
}

fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FRAME_HEADER_BYTES + payload.len());
    out.push(kind);
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn json<T: Serialize>(kind: u8, value: &T) -> Vec<u8> {
    // Two numbers or two strings always serialize.
    frame(
        kind,
        nerve_compat::json::stringify(value)
            .unwrap_or_default()
            .as_bytes(),
    )
}

pub fn encode_header(header: &SpeechStreamHeader) -> Vec<u8> {
    json(HEADER, header)
}

/// Mono signed 16-bit samples, one sentence.
pub fn encode_pcm(samples: &[i16]) -> Vec<u8> {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    frame(PCM, &bytes)
}

/// The part of the request text the next PCM frame speaks.
pub fn encode_mark(start: u32, end: u32) -> Vec<u8> {
    frame(MARK, &[start.to_le_bytes(), end.to_le_bytes()].concat())
}

pub fn encode_error(error: &SpeechStreamError) -> Vec<u8> {
    json(ERROR, error)
}

pub fn encode_end() -> Vec<u8> {
    frame(END, &[])
}

/// Incremental decoder: feed body bytes as they arrive, take whole frames.
#[derive(Default)]
pub struct SpeechFrameDecoder {
    pending: Vec<u8>,
}

impl SpeechFrameDecoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
    }

    /// Whether bytes of an incomplete frame remain.
    pub fn has_partial_frame(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The next whole frame, if its bytes are in.
    pub fn next_frame(&mut self) -> Result<Option<SpeechFrame>, String> {
        let Some(&[kind, a, b, c, d]) = self.pending.first_chunk::<FRAME_HEADER_BYTES>() else {
            return Ok(None);
        };
        let length = u32::from_le_bytes([a, b, c, d]) as usize;
        if length > SPEECH_FRAME_MAX_BYTES {
            return Err(format!("Speech frame too large: {length} bytes."));
        }
        let end = FRAME_HEADER_BYTES + length;
        if self.pending.len() < end {
            return Ok(None);
        }
        let frame = decode(kind, &self.pending[FRAME_HEADER_BYTES..end])?;
        self.pending.drain(..end);
        Ok(Some(frame))
    }
}

fn decode(kind: u8, payload: &[u8]) -> Result<SpeechFrame, String> {
    Ok(match kind {
        HEADER => {
            let header: SpeechStreamHeader = serde_json::from_slice(payload)
                .map_err(|error| format!("reading the speech header: {error}"))?;
            SpeechFrame::Header {
                sample_rate: u32::try_from(header.sample_rate).map_err(|e| e.to_string())?,
            }
        }
        PCM => {
            if !payload.len().is_multiple_of(2) {
                return Err("Speech PCM frame has an odd byte length.".into());
            }
            let pairs = payload.as_chunks().0;
            SpeechFrame::Pcm(pairs.iter().map(|b| i16::from_le_bytes(*b)).collect())
        }
        ERROR => {
            let error: SpeechStreamError = serde_json::from_slice(payload)
                .map_err(|error| format!("reading the speech error: {error}"))?;
            SpeechFrame::Error {
                code: error.code,
                message: error.message,
            }
        }
        END => SpeechFrame::End,
        MARK => {
            let &[a, b, c, d, e, f, g, h] = payload else {
                return Err("Speech mark frame must be 8 bytes.".into());
            };
            SpeechFrame::Mark {
                start: u32::from_le_bytes([a, b, c, d]),
                end: u32::from_le_bytes([e, f, g, h]),
            }
        }
        _ => return Err(format!("Unknown speech frame type {kind}.")),
    })
}
