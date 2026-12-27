//! Temporary, opt-in with `NERVE_DICTATE_CLIPS=1`: each dictation as it reached the
//! server, kept on disk to build a benchmark. Never uploaded.

use std::path::PathBuf;

use serde_json::json;

use super::ClipRecorder;

#[derive(Clone, Debug)]
pub struct DictationClip {
    pub created_at_ms: i64,
    /// The uploaded audio exactly as received.
    pub audio: Vec<u8>,
    pub extension: &'static str,
    pub duration_ms: f64,
    pub provider: &'static str,
    pub model: String,
    pub pack_version: Option<String>,
    /// The engine's output before vocabulary correction.
    pub raw_text: Option<String>,
    pub text: Option<String>,
    pub vocabulary_terms: usize,
    pub languages: Vec<String>,
    /// The error code of a failed transcription.
    pub error: Option<String>,
}

pub struct ClipFolder {
    pub folder: PathBuf,
    pub nerve_version: String,
}

/// `20261208T101523Z-3f9c`
fn clip_id(created_at: &str) -> String {
    let seconds = created_at.get(..19).unwrap_or(created_at);
    let stamp: String = seconds
        .chars()
        .filter(|c| !matches!(c, '-' | ':'))
        .collect();
    let random = uuid::Uuid::new_v4();
    let bytes = random.as_bytes();
    format!("{stamp}Z-{:02x}{:02x}", bytes[0], bytes[1])
}

async fn write(folder: PathBuf, version: String, clip: DictationClip) -> std::io::Result<()> {
    let created_at = nerve_compat::date::to_iso_string(clip.created_at_ms).unwrap_or_default();
    let id = clip_id(&created_at);
    tokio::fs::create_dir_all(&folder).await?;
    tokio::fs::write(folder.join(format!("{id}.{}", clip.extension)), &clip.audio).await?;
    let meta = json!({
        "id": id,
        "createdAt": created_at,
        "nerveVersion": version,
        "durationMs": nerve_compat::json::parse(&nerve_compat::number::to_js_string(clip.duration_ms))
            .unwrap_or_default(),
        "provider": clip.provider,
        "model": clip.model,
        "packVersion": clip.pack_version,
        "rawText": clip.raw_text,
        "text": clip.text,
        "vocabularyTerms": clip.vocabulary_terms,
        "languages": clip.languages,
        "error": clip.error,
    });
    let text = nerve_compat::json::stringify_pretty(&meta)?;
    tokio::fs::write(folder.join(format!("{id}.json")), format!("{text}\n")).await
}

impl ClipRecorder for ClipFolder {
    /// Saves in the background; failures are only reported.
    fn record(&self, clip: DictationClip) {
        let folder = self.folder.clone();
        let version = self.nerve_version.clone();
        tokio::spawn(async move {
            if let Err(error) = write(folder, version, clip).await {
                tracing::warn!("Could not save dictation clip: {error}");
            }
        });
    }
}

#[cfg(test)]
#[path = "tests/clips.rs"]
mod tests;
