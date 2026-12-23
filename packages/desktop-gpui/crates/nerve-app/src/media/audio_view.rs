//! Audio tab content: a quiet page with the file's name and a floating
//! transport that never auto-hides (audio has no picture under it).
//!
//! MP3, WAV, FLAC, Ogg Vorbis and AAC/M4A decode in-process with symphonia;
//! Opus (`.opus`, `.weba`, Opus in Ogg) goes through an ffmpeg child process
//! reading from the loopback relay. Both feed `rodio` through [`AudioOutput`],
//! whose consumed frames are the playback position.

use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, SharedString, Task,
    Window, div,
};
use nerve_ui::prelude::*;

use super::MediaEvent;
use super::audio_decode;
use super::ffmpeg::FfmpegTools;
use super::ffmpeg_ui::{FfmpegGate, GateEvent};
use super::pipeline::AudioPipeline;
use super::probe;
use super::relay::{Relay, RelayHandle};
use super::source::RangeSource;
use super::transport::{TransportControls, TransportState, handle_key, transport_bar};
use crate::audio::AudioOutput;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Backend {
    Unknown,
    Symphonia,
    Ffmpeg,
}

#[derive(Clone, PartialEq)]
enum Phase {
    Loading,
    Ready,
    Failed(SharedString),
}

/// Opus has no symphonia decoder: by extension, or by the `OpusHead` packet
/// near the start of an Ogg stream.
fn is_opus(ext: &str, head: &[u8]) -> bool {
    matches!(ext, "opus" | "weba")
        || (head.starts_with(b"OggS") && head.windows(8).any(|w| w == b"OpusHead"))
}

struct Started {
    feed: crate::audio::PcmFeed,
    pipeline: Option<AudioPipeline>,
    info: Option<audio_decode::AudioInfo>,
}

pub struct AudioView {
    source: Arc<dyn RangeSource>,
    name: SharedString,
    ext: String,
    focus: FocusHandle,
    backend: Backend,
    phase: Phase,
    /// Seconds; 0 while unknown.
    duration: f64,
    detail: Option<String>,
    output: Option<AudioOutput>,
    /// The user's intent: shown as Pause while playing or about to.
    playing: bool,
    ended: bool,
    stream_ready: bool,
    /// Where the stream is (or is being) started.
    resume_at: f64,
    generation: u64,
    volume: f32,
    muted: bool,
    speed: f32,
    speed_menu: bool,
    no_device: bool,
    gate: Entity<FfmpegGate>,
    tools: Option<Arc<FfmpegTools>>,
    relay: Option<RelayHandle>,
    pipeline: Option<AudioPipeline>,
    open_action: bool,
    tick: Option<Task<()>>,
    _subscription: gpui::Subscription,
}

impl EventEmitter<MediaEvent> for AudioView {}

impl Focusable for AudioView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AudioView {
    /// `name` is the file name (its extension picks the demuxer hint).
    pub fn new(source: Arc<dyn RangeSource>, name: &str, cx: &mut Context<Self>) -> Self {
        let gate = cx.new(|cx| FfmpegGate::new("Audio preview of Opus needs ffmpeg", cx));
        let subscription = cx.subscribe(&gate, |this: &mut Self, _, event, cx| match event {
            GateEvent::Ready(tools) => this.ffmpeg_ready(tools.clone(), cx),
            GateEvent::Missing => cx.notify(),
            GateEvent::Open => cx.emit(MediaEvent::Open),
            GateEvent::CopyPath => cx.emit(MediaEvent::CopyPath),
        });
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        let view = Self {
            source: source.clone(),
            name: name.to_string().into(),
            ext: ext.clone(),
            focus: cx.focus_handle(),
            backend: Backend::Unknown,
            phase: Phase::Loading,
            duration: 0.,
            detail: None,
            output: None,
            playing: false,
            ended: false,
            stream_ready: false,
            resume_at: 0.,
            generation: 0,
            volume: 1.,
            muted: false,
            speed: 1.,
            speed_menu: false,
            no_device: false,
            gate,
            tools: None,
            relay: None,
            pipeline: None,
            open_action: false,
            tick: None,
            _subscription: subscription,
        };
        let detect = cx.background_spawn(async move {
            let head = source.read_range(0, 512).unwrap_or_default();
            is_opus(&ext, &head)
        });
        cx.spawn(async move |this, cx| {
            let opus = detect.await;
            let _ = this.update(cx, |this, cx| {
                if opus {
                    this.backend = Backend::Ffmpeg;
                    this.gate.update(cx, |g, cx| g.check(cx));
                } else {
                    this.backend = Backend::Symphonia;
                    this.begin(0., cx);
                }
            });
        })
        .detach();
        view
    }

    /// Shows the Open in default app action in the top-end bar; the host handles
    /// [`MediaEvent::Open`].
    pub fn with_open_action(mut self) -> Self {
        self.open_action = true;
        self
    }

    /// Starts playing when the stream is ready.
    pub fn play(&mut self, cx: &mut Context<Self>) {
        if !self.playing {
            self.toggle_play(cx);
        }
    }

    /// The "Set ffmpeg location" action of the host's More menu.
    pub fn show_ffmpeg_location(&mut self, cx: &mut Context<Self>) {
        self.gate.update(cx, |g, cx| g.show_panel(cx));
    }

    pub fn is_playing(&self) -> bool {
        self.playing && !self.ended
    }

    pub fn position(&self) -> f64 {
        let pos = match (&self.output, self.stream_ready) {
            (Some(out), true) => out.position(),
            _ => self.resume_at,
        };
        if self.duration > 0. {
            pos.min(self.duration)
        } else {
            pos
        }
    }

    fn ffmpeg_ready(&mut self, tools: Arc<FfmpegTools>, cx: &mut Context<Self>) {
        match Relay::global().register(self.source.clone()) {
            Ok(handle) => {
                let url = handle.url().to_string();
                self.relay = Some(handle);
                self.tools = Some(tools.clone());
                let probing = cx.background_spawn(async move { probe::probe(&tools, &url) });
                cx.spawn(async move |this, cx| {
                    let result = probing.await;
                    let _ = this.update(cx, |this, cx| match result {
                        Ok(info) if info.audio.is_some() => {
                            this.duration = info.duration.unwrap_or(0.);
                            let codec = info.audio.map(|a| a.codec).unwrap_or_default();
                            this.detail = Some(format!("{} · {codec}", this.format_name()));
                            this.begin(0., cx);
                        }
                        Ok(_) => this.fail("The file has no audio stream", cx),
                        Err(e) => this.fail(&e, cx),
                    });
                })
                .detach();
            }
            Err(e) => self.fail(&format!("Cannot start the media relay: {e}"), cx),
        }
    }

    fn fail(&mut self, message: &str, cx: &mut Context<Self>) {
        self.phase = Phase::Failed(message.to_string().into());
        self.playing = false;
        self.tick = None;
        cx.notify();
    }

    fn format_name(&self) -> String {
        match self.ext.as_str() {
            "" => "Audio".into(),
            "m4a" | "aac" | "mp4" => "AAC".into(),
            "oga" | "ogg" => "Ogg".into(),
            ext => ext.to_ascii_uppercase(),
        }
    }

    /// (Re)starts the stream at `at` seconds.
    fn begin(&mut self, at: f64, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.stream_ready = false;
        self.resume_at = at;
        self.ended = false;
        self.pipeline = None;
        if let Some(out) = &mut self.output {
            out.stop();
        }
        let source = self.source.clone();
        let ext = self.ext.clone();
        let backend = self.backend;
        let tools = self.tools.clone();
        let url = self.relay.as_ref().map(|r| r.url().to_string());
        let task = cx.background_spawn(async move {
            match backend {
                Backend::Ffmpeg => {
                    let (tools, url) = tools.zip(url).ok_or("ffmpeg is not ready")?;
                    let mut pipeline = AudioPipeline::start(&tools, &url, at)?;
                    let feed = pipeline.feed.take().ok_or("no audio feed")?;
                    Ok(Started {
                        feed,
                        pipeline: Some(pipeline),
                        info: None,
                    })
                }
                _ => audio_decode::start(source, &ext, at).map(|(info, feed)| Started {
                    feed,
                    pipeline: None,
                    info: Some(info),
                }),
            }
        });
        cx.spawn(async move |this, cx| {
            let result: Result<Started, String> = task.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                match result {
                    Ok(started) => this.stream_started(started, at, cx),
                    Err(e) => this.fail(&e, cx),
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn stream_started(&mut self, started: Started, at: f64, cx: &mut Context<Self>) {
        if let Some(info) = &started.info {
            if self.duration <= 0. {
                self.duration = info.duration.unwrap_or(0.);
            }
            let channels = match info.channels {
                1 => "Mono".to_string(),
                2 => "Stereo".to_string(),
                n => format!("{n} channels"),
            };
            self.detail = Some(format!(
                "{} · {} kHz · {channels}",
                self.format_name(),
                (info.sample_rate as f32 / 100.).round() / 10.
            ));
        }
        let (volume, muted, speed, paused) = (self.volume, self.muted, self.speed, !self.playing);
        let out = self.output.get_or_insert_with(AudioOutput::open);
        self.no_device = !out.has_device();
        out.set_volume(volume);
        out.set_muted(muted);
        out.set_speed(speed);
        out.start(started.feed, at, paused);
        self.pipeline = started.pipeline;
        self.stream_ready = true;
        self.phase = Phase::Ready;
        self.ensure_tick(cx);
        cx.notify();
    }

    fn ensure_tick(&mut self, cx: &mut Context<Self>) {
        if !self.playing || self.tick.is_some() {
            return;
        }
        self.tick = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep = this
                    .update(cx, |this, cx| {
                        this.on_tick(cx);
                        this.tick.is_some()
                    })
                    .unwrap_or(false);
                if !keep {
                    return;
                }
            }
        }));
    }

    fn on_tick(&mut self, cx: &mut Context<Self>) {
        if !self.playing {
            self.tick = None;
            return;
        }
        if self.stream_ready && self.output.as_ref().is_some_and(|o| o.finished()) {
            self.playing = false;
            self.ended = true;
            self.tick = None;
        }
        cx.notify();
    }

    fn state(&self) -> TransportState {
        TransportState {
            playing: self.is_playing(),
            position: if self.ended {
                self.duration
            } else {
                self.position()
            },
            duration: self.duration,
            volume: self.volume,
            muted: self.muted,
            speed: self.speed,
            failed: matches!(self.phase, Phase::Failed(_)),
            speed_menu_open: self.speed_menu,
        }
    }
}

impl TransportControls for AudioView {
    fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.ended {
            self.playing = true;
            self.begin(0., cx);
            self.ensure_tick(cx);
            return;
        }
        self.playing = !self.playing;
        if let (Some(out), true) = (&mut self.output, self.stream_ready) {
            out.set_paused(!self.playing);
        }
        if self.playing {
            self.ensure_tick(cx);
        } else {
            self.tick = None;
        }
        cx.notify();
    }

    fn seek_to(&mut self, seconds: f64, cx: &mut Context<Self>) {
        let at = if self.duration > 0. {
            seconds.clamp(0., self.duration)
        } else {
            seconds.max(0.)
        };
        if self.ended && at < self.duration {
            self.ended = false;
        }
        self.begin(at, cx);
        self.ensure_tick(cx);
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.volume = volume.clamp(0., 1.);
        self.muted = false;
        if let Some(out) = &mut self.output {
            out.set_volume(self.volume);
            out.set_muted(false);
        }
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        if let Some(out) = &mut self.output {
            out.set_muted(self.muted);
        }
        cx.notify();
    }

    fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.speed = speed;
        if let Some(out) = &mut self.output {
            out.set_speed(speed);
        }
        cx.notify();
    }

    fn speed_menu_open(&self) -> bool {
        self.speed_menu
    }

    fn set_speed_menu_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.speed_menu = open;
        cx.notify();
    }
}

impl Render for AudioView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let failed = match &self.phase {
            Phase::Failed(m) => Some(m.clone()),
            _ => None,
        };
        let needs_ffmpeg = {
            let gate = self.gate.read(cx);
            self.backend == Backend::Ffmpeg && gate.checked() && gate.tools().is_none()
        };
        let body = if let Some(message) = failed {
            EmptyState::new("Cannot play this audio", message)
                .icon(IconName::Music)
                .into_any_element()
        } else {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .pb_12()
                .child(
                    Icon::new(IconName::Music)
                        .size(IconSize::Large)
                        .color(TextColor::Placeholder),
                )
                .child(Label::new(self.name.clone()))
                .when(self.phase == Phase::Loading, |el| {
                    el.child(Spinner::new().size(IconSize::Small).color(TextColor::Muted))
                })
                .into_any_element()
        };
        let mut layer = FloatingLayer::new();
        if !needs_ffmpeg {
            if let Some(detail) = self.detail.clone() {
                layer = layer
                    .top_start(FloatingToolbar::new("audio-info", "Audio details").group(
                        FloatingToolbarGroup::new().child(FloatingToolbarText::new(detail)),
                    ));
            }
            if self.open_action {
                layer = layer.top_end(
                    FloatingToolbar::new("audio-actions", "Audio actions").group(
                        FloatingToolbarGroup::new()
                            .child(
                                FloatingToolbarButton::new("audio-open", "Open in default app")
                                    .icon(IconName::ExternalLink)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MediaEvent::Open))),
                            )
                            .child(
                                FloatingToolbarButton::new("audio-more", "More")
                                    .icon(IconName::Ellipsis)
                                    .on_click(cx.listener(|_, event: &gpui::ClickEvent, _, cx| {
                                        cx.emit(MediaEvent::More(event.position()))
                                    })),
                            ),
                    ),
                );
            }
            if self.no_device {
                layer = layer.bottom_start(FloatingNotice::new(
                    "audio-no-device",
                    "No audio output device. Playing silently.",
                ));
            }
            let state = self.state();
            layer = layer.bottom(transport_bar::<Self>("audio", &state, cx));
        }
        div()
            .id("audio-view")
            .relative()
            .size_full()
            .v_flex()
            .bg(c.surface.editor)
            .track_focus(&self.focus)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus, cx);
                }),
            )
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if !e.keystroke.modifiers.modified()
                    && handle_key(this, &e.keystroke.key, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .child(body)
            .child(self.gate.clone())
            .child(layer)
    }
}

#[cfg(test)]
#[path = "tests/audio_view.rs"]
mod tests;
