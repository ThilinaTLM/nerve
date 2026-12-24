//! ffmpeg child processes: raw BGRA frames for the picture and f32 PCM for
//! the sound (media.md, "Probe, decode, play"). A pipeline is started at a
//! media time and killed to seek or resize. Pausing needs no signal: the
//! consumer stops taking frames, the bounded queue fills, and ffmpeg blocks
//! on its full pipe.

use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};

use super::ffmpeg::FfmpegTools;
use crate::audio::{PcmFeed, pcm_channel};

/// Frames decoded ahead of the clock.
const QUEUE_FRAMES: usize = 6;

pub struct VideoFrame {
    /// Media time in seconds.
    pub pts: f64,
    /// `width * height * 4` bytes, BGRA.
    pub bgra: Vec<u8>,
}

#[derive(Default)]
struct QueueState {
    frames: VecDeque<VideoFrame>,
    /// ffmpeg finished (or failed; see `error`).
    ended: bool,
    abandoned: bool,
    error: Option<String>,
}

/// The hand-off between the reader thread and the UI.
pub struct FrameQueue {
    state: Mutex<QueueState>,
    space: Condvar,
}

impl FrameQueue {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(QueueState::default()),
            space: Condvar::new(),
        })
    }

    /// Blocks while the queue is full; `false` once the consumer is gone.
    fn push(&self, frame: VideoFrame) -> bool {
        let mut s = self.state.lock().unwrap();
        while s.frames.len() >= QUEUE_FRAMES && !s.abandoned {
            s = self.space.wait(s).unwrap();
        }
        if s.abandoned {
            return false;
        }
        s.frames.push_back(frame);
        true
    }

    fn finish(&self, error: Option<String>) {
        let mut s = self.state.lock().unwrap();
        s.ended = true;
        s.error = error;
    }

    fn abandon(&self) {
        self.state.lock().unwrap().abandoned = true;
        self.space.notify_all();
    }

    /// The frame to show at media time `now`: the latest due one, dropping
    /// the late ones before it. With `force`, the oldest frame regardless
    /// of its time (the poster, and the first frame after a seek).
    pub fn take_due(&self, now: f64, force: bool) -> Option<VideoFrame> {
        let mut s = self.state.lock().unwrap();
        let due = super::clock::due_frame(s.frames.iter().map(|f| f.pts), now);
        let ix = match due {
            Some(ix) => ix,
            None if force && !s.frames.is_empty() => 0,
            None => return None,
        };
        let frame = s.frames.drain(..=ix).next_back();
        self.space.notify_all();
        frame
    }

    /// No frame is left and none will come.
    pub fn finished(&self) -> bool {
        let s = self.state.lock().unwrap();
        s.ended && s.frames.is_empty()
    }

    pub fn error(&self) -> Option<String> {
        self.state.lock().unwrap().error.clone()
    }
}

/// Kills the child when dropped; a thread reaps it so dropping never blocks.
pub struct ProcessGuard(Option<Child>);

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

fn spawn_ffmpeg(
    tools: &FfmpegTools,
    args: &[String],
) -> Result<(Child, Arc<Mutex<String>>), String> {
    let mut child = Command::new(&tools.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot run ffmpeg: {e}"))?;
    let errors = Arc::new(Mutex::new(String::new()));
    if let Some(mut stderr) = child.stderr.take() {
        let sink = errors.clone();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.by_ref().take(16 * 1024).read_to_string(&mut text);
            *sink.lock().unwrap() = text;
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        });
    }
    Ok((child, errors))
}

fn failure(errors: &Arc<Mutex<String>>) -> String {
    // Give the stderr thread a moment to deliver what ffmpeg said.
    std::thread::sleep(std::time::Duration::from_millis(50));
    let text = errors.lock().unwrap().clone();
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("ffmpeg stopped without output")
        .to_string()
}

fn seconds(t: f64) -> String {
    format!("{:.3}", t.max(0.))
}

/// Decoded frames of a video, from `start` seconds on.
pub struct VideoPipeline {
    pub queue: Arc<FrameQueue>,
    pub width: u32,
    pub height: u32,
    _guard: ProcessGuard,
}

impl VideoPipeline {
    /// `fps` re-times the output to a constant rate so a frame's time is its
    /// index; `notify` runs after each frame is queued.
    pub fn start(
        tools: &FfmpegTools,
        url: &str,
        start: f64,
        width: u32,
        height: u32,
        fps: f64,
        notify: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let (width, height) = (width.max(2) & !1, height.max(2) & !1);
        let args: Vec<String> = [
            "-ss",
            &seconds(start),
            "-i",
            url,
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-vf",
            &format!("fps={fps:.3},scale={width}:{height}:flags=bilinear"),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "pipe:1",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let (mut child, errors) = spawn_ffmpeg(tools, &args)?;
        let mut stdout = child.stdout.take().ok_or("ffmpeg has no output")?;
        let queue = FrameQueue::new();
        let q = queue.clone();
        let frame_bytes = width as usize * height as usize * 4;
        std::thread::Builder::new()
            .name("video-frames".into())
            .spawn(move || {
                let mut index = 0u64;
                loop {
                    let mut buf = vec![0u8; frame_bytes];
                    if stdout.read_exact(&mut buf).is_err() {
                        let error = (index == 0).then(|| failure(&errors));
                        q.finish(error);
                        notify();
                        return;
                    }
                    let pts = start + index as f64 / fps;
                    index += 1;
                    if !q.push(VideoFrame { pts, bgra: buf }) {
                        return;
                    }
                    notify();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            queue,
            width,
            height,
            _guard: ProcessGuard(Some(child)),
        })
    }
}

impl Drop for VideoPipeline {
    fn drop(&mut self) {
        self.queue.abandon();
    }
}

/// ffmpeg's decoded audio (stereo f32 at 48 kHz), from `start` seconds on.
pub struct AudioPipeline {
    pub feed: Option<PcmFeed>,
    _guard: ProcessGuard,
}

const AUDIO_RATE: u32 = 48_000;
const AUDIO_CHANNELS: u16 = 2;

impl AudioPipeline {
    pub fn start(tools: &FfmpegTools, url: &str, start: f64) -> Result<Self, String> {
        let args: Vec<String> = [
            "-ss",
            &seconds(start),
            "-i",
            url,
            "-map",
            "0:a:0",
            "-vn",
            "-sn",
            "-f",
            "f32le",
            "-ac",
            "2",
            "-ar",
            "48000",
            "pipe:1",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let (mut child, _errors) = spawn_ffmpeg(tools, &args)?;
        let mut stdout = child.stdout.take().ok_or("ffmpeg has no output")?;
        let (tx, feed) = pcm_channel(AUDIO_CHANNELS, AUDIO_RATE);
        std::thread::Builder::new()
            .name("audio-frames".into())
            .spawn(move || {
                // 50 ms per chunk.
                let mut buf = vec![0u8; (AUDIO_RATE / 20) as usize * AUDIO_CHANNELS as usize * 4];
                loop {
                    let mut filled = 0;
                    while filled < buf.len() {
                        match stdout.read(&mut buf[filled..]) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => filled += n,
                        }
                    }
                    let samples = filled / 4;
                    if samples > 0 {
                        let chunk: Vec<f32> = buf[..samples * 4]
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|b| f32::from_le_bytes(*b))
                            .collect();
                        if tx.send(chunk).is_err() {
                            return;
                        }
                    }
                    if filled < buf.len() {
                        return;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            feed: Some(feed),
            _guard: ProcessGuard(Some(child)),
        })
    }
}

/// The size to decode at: the view's pixels, never above the source, with
/// the picture's aspect ratio.
pub fn fit_size(src: (u32, u32), view: (f32, f32)) -> (u32, u32) {
    let (sw, sh) = (src.0.max(1) as f32, src.1.max(1) as f32);
    let scale = (view.0.max(1.) / sw).min(view.1.max(1.) / sh).min(1.);
    let even = |v: f32| ((v.round() as u32).max(2)) & !1;
    (even(sw * scale), even(sh * scale))
}

#[cfg(test)]
#[path = "tests/pipeline.rs"]
mod tests;
