//! `u32be jsonLength`, `u32be attachmentLength`, JSON, attachment bytes.
//!
//! The `data` string of every image block and all binary values travel as attachments, so
//! large contexts never pass through the JSON parser. The frame's last member `att` says
//! where each one belongs; the JSON holds `null` there.

use std::borrow::Cow;

use nerve_compat::json::WholeNumber as _;
use serde_json::{Map, Value, json};
use tokio::io::{AsyncRead, AsyncReadExt};

pub const MAX_FRAME_BYTES: usize = 512 * 1024 * 1024;

/// A step from the frame root to a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Key(String),
    Index(usize),
}

/// Binary data and where it belongs; the frame holds `null` at that path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binary {
    pub at: Vec<Step>,
    pub bytes: Vec<u8>,
}

impl Binary {
    pub fn new<'a>(path: impl IntoIterator<Item = &'a str>, bytes: Vec<u8>) -> Self {
        Binary {
            at: path
                .into_iter()
                .map(|key| Step::Key(key.to_owned()))
                .collect(),
            bytes,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("Frame exceeds the size limit.")]
    TooLarge,
    #[error("Malformed frame: {0}")]
    Malformed(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

struct Encoder<'a> {
    binaries: &'a [Binary],
    path: Vec<Step>,
    att: Vec<Value>,
    attachments: Vec<Cow<'a, [u8]>>,
}

impl<'a> Encoder<'a> {
    fn detach(&mut self, bytes: Cow<'a, [u8]>, raw: bool) {
        let at: Vec<Value> = self
            .path
            .iter()
            .map(|step| match step {
                Step::Key(key) => Value::from(key.as_str()),
                Step::Index(index) => Value::from(*index),
            })
            .collect();
        let mut entry = json!({ "at": at, "len": bytes.len() });
        if raw {
            entry["raw"] = Value::Bool(true);
        }
        self.att.push(entry);
        self.attachments.push(bytes);
    }

    /// Takes the large values out, in the order the sidecar's encoder visits them.
    fn walk(&mut self, value: &mut Value) {
        match value {
            Value::Null => {
                let binaries = self.binaries;
                if let Some(binary) = binaries.iter().find(|binary| binary.at == self.path) {
                    self.detach(Cow::Borrowed(&binary.bytes), true);
                }
            }
            Value::Array(items) => {
                for (index, item) in items.iter_mut().enumerate() {
                    self.path.push(Step::Index(index));
                    self.walk(item);
                    self.path.pop();
                }
            }
            Value::Object(map) => {
                let image = map.get("type").and_then(Value::as_str) == Some("image");
                for (key, child) in map.iter_mut() {
                    self.path.push(Step::Key(key.clone()));
                    match child {
                        Value::String(data) if image && key == "data" => {
                            let data = std::mem::take(data);
                            self.detach(Cow::Owned(data.into_bytes()), false);
                            *child = Value::Null;
                        }
                        _ => self.walk(child),
                    }
                    self.path.pop();
                }
            }
            _ => {}
        }
    }
}

/// Encodes one frame.
pub fn encode(mut frame: Value, binaries: &[Binary]) -> Result<Vec<u8>, FrameError> {
    let mut encoder = Encoder {
        binaries,
        path: Vec::new(),
        att: Vec::new(),
        attachments: Vec::new(),
    };
    encoder.walk(&mut frame);
    if !encoder.att.is_empty()
        && let Value::Object(map) = &mut frame
    {
        map.insert("att".into(), Value::Array(std::mem::take(&mut encoder.att)));
    }
    // Contexts are large: the JSON is written behind the header, not copied there.
    let mut text = String::from("\0\0\0\0\0\0\0\0");
    nerve_compat::json::stringify_into(&mut text, &frame);
    drop(frame);
    let mut out = text.into_bytes();
    let json = out.len() - 8;
    let attached: usize = encoder.attachments.iter().map(|bytes| bytes.len()).sum();
    if json + attached > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }
    out[..4].copy_from_slice(&(json as u32).to_be_bytes());
    out[4..8].copy_from_slice(&(attached as u32).to_be_bytes());
    out.reserve_exact(attached);
    for bytes in encoder.attachments {
        out.extend_from_slice(&bytes);
    }
    Ok(out)
}

fn malformed(reason: &str) -> FrameError {
    FrameError::Malformed(reason.to_owned())
}

fn place<'a>(root: &'a mut Value, path: &[Step]) -> Option<&'a mut Value> {
    path.iter().try_fold(root, |value, step| match step {
        Step::Key(key) => value.get_mut(key.as_str()),
        Step::Index(index) => value.get_mut(*index),
    })
}

/// Restores a frame. Strings come back into the value, binary attachments are returned.
pub fn decode(json: &[u8], attachments: &[u8]) -> Result<(Value, Vec<Binary>), FrameError> {
    let text = std::str::from_utf8(json).map_err(|_| malformed("JSON is not UTF-8"))?;
    // Lenient: strings can hold lone surrogates.
    let mut frame = nerve_compat::json::parse(text)
        .map_err(|error| FrameError::Malformed(error.to_string()))?;
    let att = frame
        .as_object_mut()
        .and_then(|map: &mut Map<String, Value>| map.shift_remove("att"));
    let mut offset = 0usize;
    let mut binaries = Vec::new();
    for entry in att.as_ref().and_then(Value::as_array).into_iter().flatten() {
        let length = entry["len"]
            .whole_u64()
            .ok_or_else(|| malformed("attachment length"))?;
        let end = usize::try_from(length)
            .ok()
            .and_then(|length| offset.checked_add(length))
            .filter(|end| *end <= attachments.len())
            .ok_or_else(|| malformed("attachment lengths exceed the frame"))?;
        let bytes = &attachments[offset..end];
        offset = end;
        let at: Vec<Step> = entry["at"]
            .as_array()
            .ok_or_else(|| malformed("attachment path"))?
            .iter()
            .map(|step| match step {
                Value::String(key) => Ok(Step::Key(key.clone())),
                _ => step
                    .whole_u64()
                    .map(|index| Step::Index(index as usize))
                    .ok_or_else(|| malformed("attachment path")),
            })
            .collect::<Result<_, _>>()?;
        let slot = place(&mut frame, &at).ok_or_else(|| malformed("attachment path"))?;
        if entry["raw"] == Value::Bool(true) {
            binaries.push(Binary {
                at,
                bytes: bytes.to_vec(),
            });
        } else {
            *slot = Value::String(String::from_utf8_lossy(bytes).into_owned());
        }
    }
    if offset != attachments.len() {
        return Err(malformed("attachment lengths do not match the frame"));
    }
    Ok((frame, binaries))
}

/// Reads the next frame; `None` at a clean end of the stream.
pub async fn read(
    stream: &mut (impl AsyncRead + Unpin),
) -> Result<Option<(Value, Vec<Binary>)>, FrameError> {
    let mut header = [0u8; 8];
    if stream.read(&mut header[..1]).await? == 0 {
        return Ok(None);
    }
    stream.read_exact(&mut header[1..]).await?;
    let json = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let attachments = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if json.saturating_add(attachments) > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }
    let mut body = vec![0; json + attachments];
    stream.read_exact(&mut body).await?;
    decode(&body[..json], &body[json..]).map(Some)
}

#[cfg(test)]
#[path = "tests/frame.rs"]
mod tests;
