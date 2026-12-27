//! `POST /api/speech/synthesize`: the request, and the reading of its reply
//! (`nerve_contracts::speech_stream`).

#[cfg(not(target_family = "wasm"))]
use std::io::Read as _;
use std::ops::{ControlFlow, Range};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use nerve_contracts::speech_stream::{SpeechFrame as Frame, SpeechFrameDecoder as FrameDecoder};

use nerve_contracts::SpeechSynthesizeRequest;

use crate::DaemonTarget;
use crate::http::HttpError;
#[cfg(not(target_family = "wasm"))]
use crate::http::native::Access;

/// Longest text one request accepts, in UTF-16 units (`SPEECH_TEXT_MAX_CHARS`).
pub const SPEECH_TEXT_MAX_CHARS: usize = 20_000;
/// Loading the model and speaking the longest text stay well below this.
const SYNTHESIZE_TIMEOUT: Duration = Duration::from_secs(1800);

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
        while let Some(frame) = self.decoder.next_frame().map_err(anyhow::Error::msg)? {
            match frame {
                Frame::Header { sample_rate } => self.sample_rate = Some(sample_rate),
                Frame::Mark { start, end } => {
                    // The daemon trims the text before it counts.
                    let lead = self.text.len() - self.text.trim_start().len();
                    let trimmed = &self.text[lead..];
                    self.mark = Some(
                        lead + utf16_to_byte(trimmed, start as usize)
                            ..lead + utf16_to_byte(trimmed, end as usize),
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
    let access = Access::read(target, "/speech/synthesize")?;
    let mut call = access.agent(SYNTHESIZE_TIMEOUT).post(&access.url);
    if let Some(token) = &access.token {
        call = call.header("authorization", format!("Bearer {token}"));
    }
    let mut response = call
        .content_type("application/json")
        .send(serde_json::to_vec(request)?.as_slice())
        .context("contacting the daemon")?;
    access.accept(response.headers());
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
