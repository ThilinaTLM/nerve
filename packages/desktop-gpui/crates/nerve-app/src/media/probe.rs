//! `ffprobe` on a relay URL: duration, size, rotation, frame rate, codecs.

use std::process::{Command, Stdio};

use serde::Deserialize;

use super::ffmpeg::FfmpegTools;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaInfo {
    /// Seconds.
    pub duration: Option<f64>,
    pub format: String,
    pub video: Option<VideoStream>,
    pub audio: Option<AudioStream>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoStream {
    /// As displayed, after rotation.
    pub width: u32,
    pub height: u32,
    pub rotation: i32,
    pub fps: f64,
    pub codec: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    pub codec: String,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    streams: Vec<RawStream>,
    format: Option<RawFormat>,
}

#[derive(Deserialize)]
struct RawFormat {
    duration: Option<String>,
    format_name: Option<String>,
}

#[derive(Deserialize)]
struct RawStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    duration: Option<String>,
    #[serde(default)]
    tags: std::collections::HashMap<String, String>,
    #[serde(default)]
    side_data_list: Vec<serde_json::Value>,
    #[serde(default)]
    disposition: std::collections::HashMap<String, i64>,
}

fn rate(text: Option<&str>) -> Option<f64> {
    let (n, d) = text?.split_once('/')?;
    let (n, d): (f64, f64) = (n.parse().ok()?, d.parse().ok()?);
    (n > 0. && d > 0.).then(|| n / d)
}

fn rotation(stream: &RawStream) -> i32 {
    let from_side = stream
        .side_data_list
        .iter()
        .find_map(|d| d.get("rotation").and_then(|r| r.as_f64()))
        .map(|r| r as i32);
    let from_tag = stream
        .tags
        .get("rotate")
        .and_then(|r| r.parse::<i32>().ok());
    (from_side.or(from_tag).unwrap_or(0)).rem_euclid(360)
}

pub fn parse(json: &str) -> Result<MediaInfo, String> {
    let raw: Raw = serde_json::from_str(json).map_err(|e| format!("ffprobe output: {e}"))?;
    let mut info = MediaInfo {
        duration: raw
            .format
            .as_ref()
            .and_then(|f| f.duration.as_deref())
            .and_then(|d| d.parse().ok()),
        format: raw.format.and_then(|f| f.format_name).unwrap_or_default(),
        ..MediaInfo::default()
    };
    for stream in &raw.streams {
        match stream.codec_type.as_deref() {
            Some("video") if info.video.is_none() => {
                // Cover art is a "video" stream; it is not a movie.
                if stream.disposition.get("attached_pic") == Some(&1) {
                    continue;
                }
                let (w, h) = (stream.width.unwrap_or(0), stream.height.unwrap_or(0));
                if w == 0 || h == 0 {
                    continue;
                }
                let rot = rotation(stream);
                let (width, height) = if rot == 90 || rot == 270 {
                    (h, w)
                } else {
                    (w, h)
                };
                info.video = Some(VideoStream {
                    width,
                    height,
                    rotation: rot,
                    fps: rate(stream.avg_frame_rate.as_deref())
                        .or_else(|| rate(stream.r_frame_rate.as_deref()))
                        .unwrap_or(30.),
                    codec: stream.codec_name.clone().unwrap_or_default(),
                });
                if info.duration.is_none() {
                    info.duration = stream.duration.as_deref().and_then(|d| d.parse().ok());
                }
            }
            Some("audio") if info.audio.is_none() => {
                info.audio = Some(AudioStream {
                    codec: stream.codec_name.clone().unwrap_or_default(),
                });
                if info.duration.is_none() {
                    info.duration = stream.duration.as_deref().and_then(|d| d.parse().ok());
                }
            }
            _ => {}
        }
    }
    Ok(info)
}

/// Runs ffprobe on `url`. Blocks: call from a background thread.
pub fn probe(tools: &FfmpegTools, url: &str) -> Result<MediaInfo, String> {
    let out = Command::new(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_streams",
            "-show_format",
            url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Cannot run ffprobe: {e}"))?;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr);
        let text = text.trim();
        return Err(if text.is_empty() {
            "ffprobe could not read the file".into()
        } else {
            text.lines().last().unwrap_or(text).to_string()
        });
    }
    parse(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(test)]
#[path = "tests/probe.rs"]
mod tests;
