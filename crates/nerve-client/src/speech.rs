//! `POST /api/speech/synthesize`: the request, and the decoder of its reply
//! (`contracts/src/domains/speech/speech-stream.ts`), a sequence of frames
//! `[type: u8][length: u32 little-endian][payload]`.

#[cfg(not(target_family = "wasm"))]
use std::io::Read as _;
use std::ops::{ControlFlow, Range};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use nerve_contracts::{SpeechStreamError, SpeechStreamHeader};

use nerve_contracts::SpeechSynthesizeRequest;

use crate::DaemonTarget;
use crate::http::HttpError;
#[cfg(not(target_family = "wasm"))]
use crate::http::native::{agent, url};

/// Longest text one request accepts, in UTF-16 units (`SPEECH_TEXT_MAX_CHARS`).
pub const SPEECH_TEXT_MAX_CHARS: usize = 20_000;
/// Largest payload the decoder accepts (`SPEECH_FRAME_MAX_BYTES`).
const FRAME_MAX_BYTES: usize = 16 * 1024 * 1024;
const FRAME_HEADER_BYTES: usize = 5;
/// Loading the model and speaking the longest text stay well below this.
const SYNTHESIZE_TIMEOUT: Duration = Duration::from_secs(1800);

/// One frame of the stream. Mark offsets are UTF-16 units of the request text.
#[derive(Debug, Clone, PartialEq)]
enum Frame {
    Header { sample_rate: u32 },
    Mark { start: usize, end: usize },
    Pcm(Vec<i16>),
    Error { code: String, message: String },
    End,
}

/// Incremental decoder: feed body bytes as they arrive, take whole frames.
#[derive(Default)]
struct FrameDecoder {
    pending: Vec<u8>,
}

impl FrameDecoder {
    fn push(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
    }

    /// The next whole frame, if its bytes are in.
    fn next(&mut self) -> Result<Option<Frame>> {
        let Some(head) = self.pending.first_chunk::<FRAME_HEADER_BYTES>() else {
            return Ok(None);
        };
        let kind = head[0];
        let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
        if length > FRAME_MAX_BYTES {
            bail!("Speech frame too large: {length} bytes.");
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

fn decode(kind: u8, payload: &[u8]) -> Result<Frame> {
    Ok(match kind {
        1 => {
            let header: SpeechStreamHeader =
                serde_json::from_slice(payload).context("reading the speech header")?;
            Frame::Header {
                sample_rate: u32::try_from(header.sample_rate)?,
            }
        }
        2 => {
            if !payload.len().is_multiple_of(2) {
                bail!("Speech PCM frame has an odd byte length.");
            }
            Frame::Pcm(
                payload
                    .as_chunks()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b))
                    .collect(),
            )
        }
        3 => {
            let error: SpeechStreamError =
                serde_json::from_slice(payload).context("reading the speech error")?;
            Frame::Error {
                code: error.code,
                message: error.message,
            }
        }
        4 => Frame::End,
        5 => {
            let Ok(offsets) = <[u8; 8]>::try_from(payload) else {
                bail!("Speech mark frame must be 8 bytes.");
            };
            let at = |i: usize| {
                u32::from_le_bytes([offsets[i], offsets[i + 1], offsets[i + 2], offsets[i + 3]])
                    as usize
            };
            Frame::Mark {
                start: at(0),
                end: at(4),
            }
        }
        _ => bail!("Unknown speech frame type {kind}."),
    })
}

/// The byte offset of the UTF-16 offset `units` in `text`. One past the end
/// or inside a surrogate pair moves to the next character boundary.
fn utf16_to_byte(text: &str, units: usize) -> usize {
    let mut seen = 0;
    for (at, ch) in text.char_indices() {
        if seen >= units {
            return at;
        }
        seen += ch.len_utf16();
    }
    text.len()
}

/// A spoken sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechChunk {
    pub sample_rate: u32,
    /// The part of the request text it speaks, in bytes.
    pub range: Option<Range<usize>>,
    /// Mono.
    pub samples: Vec<i16>,
}

/// Turns the frames of one reply to `text` into chunks.
struct ChunkReader<'a> {
    text: &'a str,
    decoder: FrameDecoder,
    sample_rate: Option<u32>,
    mark: Option<Range<usize>>,
    ended: bool,
}

impl<'a> ChunkReader<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            decoder: FrameDecoder::default(),
            sample_rate: None,
            mark: None,
            ended: false,
        }
    }

    /// Takes body bytes and passes on the chunks they complete.
    fn push(
        &mut self,
        bytes: &[u8],
        on_chunk: &mut impl FnMut(SpeechChunk) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>> {
        self.decoder.push(bytes);
        while let Some(frame) = self.decoder.next()? {
            match frame {
                Frame::Header { sample_rate } => self.sample_rate = Some(sample_rate),
                Frame::Mark { start, end } => {
                    // The daemon trims the text before it counts.
                    let lead = self.text.len() - self.text.trim_start().len();
                    let trimmed = &self.text[lead..];
                    self.mark = Some(
                        lead + utf16_to_byte(trimmed, start)..lead + utf16_to_byte(trimmed, end),
                    );
                }
                Frame::Pcm(samples) => {
                    let sample_rate = self
                        .sample_rate
                        .context("Speech audio arrived before its header.")?;
                    let chunk = SpeechChunk {
                        sample_rate,
                        range: self.mark.take(),
                        samples,
                    };
                    if on_chunk(chunk).is_break() {
                        return Ok(ControlFlow::Break(()));
                    }
                }
                Frame::Error { code, message } => {
                    return Err(HttpError {
                        status: 200,
                        code: Some(code),
                        message,
                    }
                    .into());
                }
                Frame::End => {
                    self.ended = true;
                    return Ok(ControlFlow::Break(()));
                }
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

/// Speaks `request`, passing each sentence to `on_chunk` as it is made.
/// Blocks until the text is spoken; `on_chunk` returning `Break` closes the
/// connection, which stops the daemon. A refusal or a failure on the way is an
/// [`HttpError`] with the daemon's code (`SPEECH_BUSY`, …).
#[cfg(not(target_family = "wasm"))]
pub fn synthesize(
    target: &DaemonTarget,
    request: &SpeechSynthesizeRequest,
    mut on_chunk: impl FnMut(SpeechChunk) -> ControlFlow<()>,
) -> Result<()> {
    let token = target.read_token()?;
    let mut response = agent(SYNTHESIZE_TIMEOUT)
        .post(url(target, "/speech/synthesize")?)
        .header("authorization", format!("Bearer {token}"))
        .content_type("application/json")
        .send(serde_json::to_vec(request)?.as_slice())
        .context("contacting the daemon")?;
    let status = response.status();
    if !status.is_success() {
        let text = response.body_mut().read_to_string().unwrap_or_default();
        return Err(HttpError::from_response(status.as_u16(), &text, "read aloud failed").into());
    }
    let mut chunks = ChunkReader::new(&request.text);
    let mut reader = response.body_mut().as_reader();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buffer).context("reading the speech")?;
        if n == 0 {
            break;
        }
        if chunks.push(&buffer[..n], &mut on_chunk)?.is_break() {
            return Ok(());
        }
    }
    if !chunks.ended {
        bail!("The speech ended early.");
    }
    Ok(())
}

/// [`synthesize`] in a browser: the same, without blocking the page.
#[cfg(target_family = "wasm")]
pub async fn synthesize(
    target: &DaemonTarget,
    request: &SpeechSynthesizeRequest,
    mut on_chunk: impl FnMut(SpeechChunk) -> ControlFlow<()>,
) -> Result<()> {
    let DaemonTarget::Server(origin) = target;
    let mut chunks = ChunkReader::new(&request.text);
    let mut stopped = false;
    let body = serde_json::to_vec(request)?;
    let reply = crate::http::web::post_stream(
        origin,
        "/speech/synthesize",
        &body,
        SYNTHESIZE_TIMEOUT,
        |bytes| {
            let flow = chunks.push(bytes, &mut on_chunk)?;
            stopped = flow.is_break();
            Ok(flow)
        },
    )
    .await?;
    if let Err((status, text)) = reply {
        return Err(HttpError::from_response(status, &text, "read aloud failed").into());
    }
    if !stopped && !chunks.ended {
        bail!("The speech ended early.");
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/speech.rs"]
mod tests;
