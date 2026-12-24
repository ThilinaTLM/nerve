//! Fits images to the limits of the model's provider, for one request only. Stored
//! messages never change. An image that cannot be prepared becomes a text placeholder, so
//! one bad image does not fail every later turn.
//!
//! Port of `harness/src/models/image/{policy,normalization}.ts`. The codec is area 09's.

use nerve_compat::{base64, text, utf16};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

const MANY_IMAGE_THRESHOLD: usize = 20;
const CACHE_MAX_ENTRIES: usize = 64;
const CACHE_MAX_CHARS: usize = 96 * 1024 * 1024;

const ALL_FORMATS: &[&str] = &["png", "jpeg", "gif", "webp"];
// Animated or not, gif is only passed through where documented as accepted.
const COMMON_FORMATS: &[&str] = &["png", "jpeg", "webp"];
const OUTPUT: &[&str] = &["png", "jpeg"];

/// Limits for one request. Sizes are base64 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImagePolicy {
    pub family: &'static str,
    pub max_dimension: u32,
    pub max_base64_bytes: usize,
    pub accepted_formats: &'static [&'static str],
    pub output_formats: &'static [&'static str],
}

/// Per-provider image limits (2026 docs). Claude models behind proxies or Bedrock have
/// Claude's limits.
pub fn policy_for_model(api: &str, model_id: &str, image_count: usize) -> ImagePolicy {
    let id = text::to_lower_case(model_id);
    let family = if matches!(api, "anthropic-messages" | "anthropic") || id.contains("claude") {
        "anthropic"
    } else {
        match api {
            "bedrock-converse-stream" => "bedrock",
            "openai-responses" | "azure-openai-responses" | "openai-codex-responses" => "openai",
            "google-generative-ai" | "google-vertex" => "google",
            _ => "default",
        }
    };
    let (max_dimension, max_base64_bytes, accepted_formats) = match family {
        "anthropic" if image_count > MANY_IMAGE_THRESHOLD => (2000, 5_000_000, ALL_FORMATS),
        "anthropic" | "bedrock" => (8000, 5_000_000, ALL_FORMATS),
        "openai" => (2048, 10_000_000, COMMON_FORMATS),
        "google" => (4096, 5_000_000, COMMON_FORMATS),
        _ => (2048, 4_000_000, COMMON_FORMATS),
    };
    ImagePolicy {
        family,
        max_dimension,
        max_base64_bytes,
        accepted_formats,
        output_formats: OUTPUT,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedImage {
    /// The new bytes; unused when `changed` is false.
    pub data: Vec<u8>,
    /// The type the bytes really have.
    pub mime_type: String,
    pub changed: bool,
}

pub type CodecFuture<'a> = Pin<Box<dyn Future<Output = Result<PreparedImage, String>> + Send + 'a>>;

/// Decodes and re-encodes images (`nerve-media::image::prepare`).
pub trait ImageCodec: Send + Sync {
    fn prepare<'a>(&'a self, bytes: &'a [u8], policy: &'a ImagePolicy) -> CodecFuture<'a>;
}

#[derive(Debug, Clone)]
enum Outcome {
    Unchanged,
    Prepared {
        data: Option<Arc<str>>,
        mime_type: String,
    },
    Failed(String),
}

type Key = ([u8; 32], ImagePolicy);

#[derive(Default)]
struct Cache {
    /// Least recently used first.
    entries: VecDeque<(Key, Outcome, usize)>,
    chars: usize,
}

impl Cache {
    fn get(&mut self, key: &Key) -> Option<Outcome> {
        let index = self.entries.iter().position(|entry| entry.0 == *key)?;
        let entry = self.entries.remove(index)?;
        let outcome = entry.1.clone();
        self.entries.push_back(entry);
        Some(outcome)
    }

    fn set(&mut self, key: Key, outcome: Outcome) {
        if self.get(&key).is_some() {
            return;
        }
        let size = match &outcome {
            Outcome::Prepared {
                data: Some(data), ..
            } => data.len(),
            _ => 0,
        };
        self.entries.push_back((key, outcome, size));
        self.chars += size;
        while self.entries.len() > CACHE_MAX_ENTRIES || self.chars > CACHE_MAX_CHARS {
            let Some((_, _, size)) = self.entries.pop_front() else {
                break;
            };
            self.chars -= size;
        }
    }
}

/// Prepares model messages, keeping a small cache so history is not processed again on
/// every turn.
pub struct ImagePreparer {
    codec: Arc<dyn ImageCodec>,
    cache: Mutex<Cache>,
}

/// The blocks of a message that can hold images.
fn blocks(message: &Value) -> Option<&Vec<Value>> {
    match message["role"].as_str() {
        Some("user" | "toolResult") => message["content"].as_array(),
        _ => None,
    }
}

fn is_image(block: &Value) -> bool {
    block["type"] == "image"
}

impl ImagePreparer {
    pub fn new(codec: Arc<dyn ImageCodec>) -> Self {
        ImagePreparer {
            codec,
            cache: Mutex::default(),
        }
    }

    pub async fn prepare(&self, mut messages: Vec<Value>, api: &str, model_id: &str) -> Vec<Value> {
        let count = messages
            .iter()
            .filter_map(blocks)
            .flatten()
            .filter(|block| is_image(block))
            .count();
        if count == 0 {
            return messages;
        }
        let policy = policy_for_model(api, model_id, count);
        for message in &mut messages {
            if blocks(message).is_none() {
                continue;
            }
            let Some(content) = message["content"].as_array_mut() else {
                continue;
            };
            for block in content.iter_mut().filter(|block| is_image(block)) {
                self.prepare_block(block, &policy).await;
            }
        }
        messages
    }

    async fn prepare_block(&self, block: &mut Value, policy: &ImagePolicy) {
        let data = block["data"].as_str().unwrap_or_default();
        let mime_type = block["mimeType"].as_str().unwrap_or_default();
        let key = (Sha256::digest(data.as_bytes()).into(), *policy);
        let cached = self.cache.lock().unwrap().get(&key);
        let outcome = match cached {
            Some(outcome) => outcome,
            None => {
                let outcome = self.run(data, mime_type, policy).await;
                self.cache.lock().unwrap().set(key, outcome.clone());
                outcome
            }
        };
        match outcome {
            Outcome::Unchanged => {}
            Outcome::Prepared {
                data: None,
                mime_type,
            } => {
                block["mimeType"] = Value::from(mime_type);
            }
            Outcome::Prepared {
                data: Some(data),
                mime_type,
            } => {
                *block = json!({ "type": "image", "data": &*data, "mimeType": mime_type });
            }
            Outcome::Failed(reason) => {
                let note = omitted_text(data, mime_type, &reason);
                *block = json!({ "type": "text", "text": note });
            }
        }
    }

    async fn run(&self, data: &str, mime_type: &str, policy: &ImagePolicy) -> Outcome {
        match self.codec.prepare(&base64::decode(data), policy).await {
            Ok(prepared) if prepared.changed => Outcome::Prepared {
                data: Some(base64::encode(&prepared.data).into()),
                mime_type: prepared.mime_type,
            },
            // Providers reject a declared media type that does not match the bytes.
            Ok(prepared) if normalize_mime_type(mime_type) != prepared.mime_type => {
                Outcome::Prepared {
                    data: None,
                    mime_type: prepared.mime_type,
                }
            }
            Ok(_) => Outcome::Unchanged,
            Err(error) => {
                tracing::error!(
                    "Could not prepare image ({}) for {}: {error}",
                    utf16::truncate(mime_type, 100),
                    policy.family
                );
                Outcome::Failed(utf16::truncate(&error, 200).to_owned())
            }
        }
    }
}

fn normalize_mime_type(mime_type: &str) -> String {
    let normalized = text::to_lower_case(text::trim(mime_type));
    if normalized == "image/jpg" {
        "image/jpeg".to_owned()
    } else {
        normalized
    }
}

fn omitted_text(data: &str, mime_type: &str, reason: &str) -> String {
    let size = dimensions(&base64::decode(data))
        .map(|(width, height)| format!("{width}x{height} "))
        .unwrap_or_default();
    let mime_type = utf16::truncate(mime_type, 100);
    format!("[Image omitted: could not be prepared for this model ({size}{mime_type}): {reason}]")
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Width and height from PNG, JPEG or WebP headers (not GIF).
fn dimensions(source: &[u8]) -> Option<(u32, u32)> {
    if source.len() >= 24 && source.starts_with(PNG_SIGNATURE) {
        let at = |offset: usize| {
            u32::from_be_bytes([
                source[offset],
                source[offset + 1],
                source[offset + 2],
                source[offset + 3],
            ])
        };
        return Some((at(16), at(20)));
    }
    jpeg_dimensions(source).or_else(|| webp_dimensions(source))
}

fn jpeg_dimensions(source: &[u8]) -> Option<(u32, u32)> {
    if source.len() < 4 || source[0] != 0xff || source[1] != 0xd8 {
        return None;
    }
    let word = |offset: usize| u32::from(u16::from_be_bytes([source[offset], source[offset + 1]]));
    let mut offset = 2;
    while offset + 3 < source.len() {
        if source[offset] != 0xff {
            offset += 1;
            continue;
        }
        let marker = source[offset + 1];
        offset += 2;
        if marker == 0xd8 || marker == 0xd9 {
            continue;
        }
        if offset + 1 >= source.len() {
            return None;
        }
        let length = word(offset) as usize;
        if length < 2 || offset + length > source.len() {
            return None;
        }
        let start_of_frame =
            (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
        if start_of_frame && length >= 7 {
            return Some((word(offset + 5), word(offset + 3)));
        }
        offset += length;
    }
    None
}

fn webp_dimensions(source: &[u8]) -> Option<(u32, u32)> {
    if source.len() < 30 || &source[0..4] != b"RIFF" || &source[8..12] != b"WEBP" {
        return None;
    }
    let little = |offset: usize, count: usize| {
        source[offset..offset + count]
            .iter()
            .rev()
            .fold(0u32, |value, byte| (value << 8) | u32::from(*byte))
    };
    match &source[12..16] {
        b"VP8X" => Some((1 + little(24, 3), 1 + little(27, 3))),
        b"VP8 " => Some((little(26, 2) & 0x3fff, little(28, 2) & 0x3fff)),
        b"VP8L" if source[20] == 0x2f => {
            let bits = little(21, 4);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/images.rs"]
mod tests;
