//! Video tab content (media.md, "Video"): frames from an ffmpeg child
//! process painted through `img()`, inset by the floating layer's padding so
//! the picture lines up with the bars, a floating transport that fades out
//! while playing, and the "needs ffmpeg" state.
//!
//! Clock: the audio output's position when the file has sound, the wall
//! clock otherwise (and when the audio path ends early). Frames are shown
//! when due and dropped when late. Seek and resize restart both ffmpeg
//! processes at the current time; the last frame stays up until the next
//! one arrives.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::prelude::*;
use gpui::{
    Bounds, Context, DispatchPhase, Entity, EventEmitter, FocusHandle, Focusable, ImageSource,
    KeyDownEvent, MouseMoveEvent, ObjectFit, Pixels, RenderImage, SharedString, Task, Window,
    canvas, div, img,
};
use nerve_ui::prelude::*;

use super::MediaEvent;
use super::clock::WallClock;
use super::ffmpeg::FfmpegTools;
use super::ffmpeg_ui::{FfmpegGate, GateEvent};
use super::pipeline::{AudioPipeline, VideoPipeline, fit_size};
use super::probe::{self, MediaInfo};
use super::relay::{Relay, RelayHandle};
use super::source::RangeSource;
use super::transport::{TransportControls, TransportState, handle_key, transport_bar};
use crate::audio::AudioOutput;

/// The transport fades after this long without pointer or key activity.
const IDLE_AFTER: Duration = Duration::from_millis(2500);
/// Wait this long after the last size change before restarting at a new size.
const RESIZE_SETTLE: Duration = Duration::from_millis(300);

#[derive(Clone, PartialEq)]
enum Phase {
    Loading,
    Ready,
    Failed(SharedString),
}

pub struct VideoView {
    source: Arc<dyn RangeSource>,
    focus: FocusHandle,
    gate: Entity<FfmpegGate>,
    tools: Option<Arc<FfmpegTools>>,
    relay: Option<RelayHandle>,
    phase: Phase,
    info: Option<MediaInfo>,
    video: Option<VideoPipeline>,
    audio: Option<AudioPipeline>,
    output: Option<AudioOutput>,
    /// Audio is the master clock; false for silent files and after the
    /// audio path ended.
    audio_clock: bool,
    wall: WallClock,
    playing: bool,
    ended: bool,
    /// Where the pipelines were started.
    resume_at: f64,
    awaiting_first: bool,
    current: Option<Arc<RenderImage>>,
    view_size: Rc<Cell<gpui::Size<Pixels>>>,
    scale: f32,
    rem_size: f32,
    resize_task: Option<Task<()>>,
    activity: Rc<Cell<Instant>>,
    volume: f32,
    muted: bool,
    speed: f32,
    speed_menu: bool,
    no_device: bool,
    open_action: bool,
    frames_tx: mpsc::UnboundedSender<()>,
    _tasks: Vec<Task<()>>,
    _subscription: gpui::Subscription,
}

impl EventEmitter<MediaEvent> for VideoView {}

impl Focusable for VideoView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl VideoView {
    pub fn new(source: Arc<dyn RangeSource>, cx: &mut Context<Self>) -> Self {
        let gate = cx.new(|cx| FfmpegGate::new("Video preview needs ffmpeg", cx));
        let subscription = cx.subscribe(&gate, |this: &mut Self, _, event, cx| match event {
            GateEvent::Ready(tools) => this.ffmpeg_ready(tools.clone(), cx),
            GateEvent::Missing => cx.notify(),
            GateEvent::Open => cx.emit(MediaEvent::Open),
            GateEvent::CopyPath => cx.emit(MediaEvent::CopyPath),
        });
        // Decoder threads poke this when a frame is queued.
        let (frames_tx, mut frames_rx) = mpsc::unbounded::<()>();
        let pump = cx.spawn(async move |this, cx| {
            while frames_rx.next().await.is_some() {
                while frames_rx.try_recv().is_ok() {}
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        gate.update(cx, |g, cx| g.check(cx));
        Self {
            source,
            focus: cx.focus_handle(),
            gate,
            tools: None,
            relay: None,
            phase: Phase::Loading,
            info: None,
            video: None,
            audio: None,
            output: None,
            audio_clock: false,
            wall: WallClock::new(0.),
            playing: false,
            ended: false,
            resume_at: 0.,
            awaiting_first: true,
            current: None,
            view_size: Rc::new(Cell::new(gpui::Size::default())),
            scale: 1.,
            rem_size: 16.,
            resize_task: None,
            activity: Rc::new(Cell::new(Instant::now())),
            volume: 1.,
            muted: false,
            speed: 1.,
            speed_menu: false,
            no_device: false,
            open_action: false,
            frames_tx,
            _tasks: vec![pump],
            _subscription: subscription,
        }
    }

    pub fn with_open_action(mut self) -> Self {
        self.open_action = true;
        self
    }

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

    fn duration(&self) -> f64 {
        self.info.as_ref().and_then(|i| i.duration).unwrap_or(0.)
    }

    pub fn position(&self) -> f64 {
        let pos = if self.audio_clock {
            self.output
                .as_ref()
                .map_or(self.resume_at, |o| o.position())
        } else {
            self.wall.position()
        };
        let d = self.duration();
        if d > 0. { pos.min(d) } else { pos }
    }

    fn ffmpeg_ready(&mut self, tools: Arc<FfmpegTools>, cx: &mut Context<Self>) {
        let relay = match Relay::global().register(self.source.clone()) {
            Ok(r) => r,
            Err(e) => return self.fail(&format!("Cannot start the media relay: {e}"), cx),
        };
        let url = relay.url().to_string();
        self.relay = Some(relay);
        self.tools = Some(tools.clone());
        let probing = cx.background_spawn(async move { probe::probe(&tools, &url) });
        cx.spawn(async move |this, cx| {
            let result = probing.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(info) if info.video.is_some() => {
                    this.info = Some(info);
                    this.phase = Phase::Ready;
                    this.begin(0., cx);
                }
                Ok(_) => this.fail("The file has no video stream.", cx),
                Err(e) => this.fail(&e, cx),
            });
        })
        .detach();
    }

    fn fail(&mut self, message: &str, cx: &mut Context<Self>) {
        self.phase = Phase::Failed(message.to_string().into());
        self.playing = false;
        self.video = None;
        self.audio = None;
        cx.notify();
    }

    /// The decode size for the current view, in pixels.
    fn target_size(&self) -> (u32, u32) {
        let src = self
            .info
            .as_ref()
            .and_then(|i| i.video.as_ref())
            .map_or((640, 360), |v| (v.width, v.height));
        let size = self.view_size.get();
        let pad = 2. * FLOATING_INSET.0 * self.rem_size;
        let view = (
            (f32::from(size.width) - pad).max(0.) * self.scale,
            (f32::from(size.height) - pad).max(0.) * self.scale,
        );
        if view.0 < 2. || view.1 < 2. {
            fit_size(src, (1280., 720.))
        } else {
            fit_size(src, view)
        }
    }

    /// (Re)starts both ffmpeg processes at `at` seconds.
    fn begin(&mut self, at: f64, cx: &mut Context<Self>) {
        let (Some(tools), Some(relay), Some(info)) = (&self.tools, &self.relay, &self.info) else {
            return;
        };
        let Some(video) = &info.video else { return };
        let url = relay.url().to_string();
        let (w, h) = self.target_size();
        let tx = self.frames_tx.clone();
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        self.video = None;
        self.audio = None;
        match VideoPipeline::start(tools, &url, at, w, h, video.fps.clamp(1., 60.), notify) {
            Ok(p) => self.video = Some(p),
            Err(e) => return self.fail(&e, cx),
        }
        self.resume_at = at;
        self.awaiting_first = true;
        self.ended = false;
        self.wall.seek(at);
        if info.audio.is_some() {
            match AudioPipeline::start(tools, &url, at) {
                Ok(mut a) => {
                    let feed = a.feed.take();
                    self.audio = Some(a);
                    if let Some(feed) = feed {
                        let (volume, muted, speed, paused) =
                            (self.volume, self.muted, self.speed, !self.playing);
                        let out = self.output.get_or_insert_with(AudioOutput::open);
                        self.no_device = !out.has_device();
                        out.set_volume(volume);
                        out.set_muted(muted);
                        out.set_speed(speed);
                        out.start(feed, at, paused);
                        self.audio_clock = true;
                    }
                }
                Err(e) => {
                    tracing::warn!("video audio unavailable: {e}");
                    self.audio_clock = false;
                }
            }
        } else {
            self.audio_clock = false;
        }
        if self.playing {
            self.wall.play();
        } else {
            self.wall.pause();
        }
        cx.notify();
    }

    /// Hands the audio clock over to the wall clock when the audio path has
    /// run out before the picture.
    fn check_clock(&mut self) {
        if self.audio_clock && self.output.as_ref().is_some_and(|o| o.finished()) {
            let pos = self.output.as_ref().map_or(0., |o| o.position());
            self.audio_clock = false;
            self.wall.seek(pos);
            if self.playing {
                self.wall.play();
            }
        }
    }

    fn take_frame(&mut self, window: &mut Window) {
        self.check_clock();
        let now = self.position();
        let Some(video) = &self.video else { return };
        let (w, h) = (video.width, video.height);
        if let Some(frame) = video.queue.take_due(now, self.awaiting_first) {
            self.awaiting_first = false;
            if let Some(buffer) = image::RgbaImage::from_raw(w, h, frame.bgra) {
                let image = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                if let Some(old) = self.current.replace(image) {
                    let _ = window.drop_image(old);
                }
            }
        }
        if self.playing && video.queue.finished() {
            let audio_done = !self.audio_clock;
            if audio_done {
                self.playing = false;
                self.ended = true;
                self.wall.pause();
                if let Some(out) = &mut self.output {
                    out.set_paused(true);
                }
            }
        }
        if self.phase == Phase::Ready
            && self.current.is_none()
            && let Some(error) = video.queue.error()
        {
            let message = error;
            self.phase = Phase::Failed(message.into());
        }
    }

    /// Restarts at a new decode size once the view has stopped resizing.
    fn watch_size(&mut self, cx: &mut Context<Self>) {
        let Some(video) = &self.video else { return };
        let (w, h) = self.target_size();
        let (cw, ch) = (video.width, video.height);
        let close = |a: u32, b: u32| (a as i64 - b as i64).unsigned_abs() * 16 <= b as u64;
        if close(w, cw) && close(h, ch) {
            self.resize_task = None;
            return;
        }
        if self.resize_task.is_some() {
            return;
        }
        self.resize_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESIZE_SETTLE).await;
            let _ = this.update(cx, |this, cx| {
                this.resize_task = None;
                let (w, h) = this.target_size();
                if this
                    .video
                    .as_ref()
                    .is_some_and(|v| v.width != w || v.height != h)
                {
                    let at = this.position();
                    this.begin(at, cx);
                }
            });
        }));
    }

    fn touch(&self) {
        self.activity.set(Instant::now());
    }

    fn state(&self) -> TransportState {
        TransportState {
            playing: self.is_playing(),
            position: if self.ended {
                self.duration()
            } else {
                self.position()
            },
            duration: self.duration(),
            volume: self.volume,
            muted: self.muted,
            speed: self.speed,
            failed: matches!(self.phase, Phase::Failed(_)),
            speed_menu_open: self.speed_menu,
        }
    }
}

impl TransportControls for VideoView {
    fn toggle_play(&mut self, cx: &mut Context<Self>) {
        self.touch();
        if self.ended {
            self.playing = true;
            self.begin(0., cx);
            return;
        }
        self.playing = !self.playing;
        if self.playing {
            self.wall.play();
        } else {
            self.wall.pause();
        }
        if let Some(out) = &mut self.output {
            out.set_paused(!self.playing);
        }
        cx.notify();
    }

    fn seek_to(&mut self, seconds: f64, cx: &mut Context<Self>) {
        self.touch();
        let d = self.duration();
        let at = if d > 0. {
            seconds.clamp(0., d)
        } else {
            seconds.max(0.)
        };
        self.begin(at, cx);
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.touch();
        self.volume = volume.clamp(0., 1.);
        self.muted = false;
        if let Some(out) = &mut self.output {
            out.set_volume(self.volume);
            out.set_muted(false);
        }
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.touch();
        self.muted = !self.muted;
        if let Some(out) = &mut self.output {
            out.set_muted(self.muted);
        }
        cx.notify();
    }

    fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.touch();
        self.speed = speed;
        self.wall.set_speed(speed as f64);
        if let Some(out) = &mut self.output {
            out.set_speed(speed);
        }
        cx.notify();
    }

    fn speed_menu_open(&self) -> bool {
        self.speed_menu
    }

    fn set_speed_menu_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.touch();
        self.speed_menu = open;
        cx.notify();
    }
}

impl Render for VideoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        self.scale = window.scale_factor();
        self.rem_size = f32::from(window.rem_size());
        self.take_frame(window);
        self.watch_size(cx);
        if self.playing {
            window.request_animation_frame();
        }
        let gate_missing = {
            let gate = self.gate.read(cx);
            gate.checked() && gate.tools().is_none()
        };
        let c = cx.theme().colors.clone();
        let failed = match &self.phase {
            Phase::Failed(m) => Some(m.clone()),
            _ => None,
        };

        // Records the picture area and watches the pointer anywhere over it.
        let measure = {
            let size = self.view_size.clone();
            let activity = self.activity.clone();
            canvas(
                {
                    let size = size.clone();
                    move |bounds: Bounds<Pixels>, _, _| size.set(bounds.size)
                },
                move |bounds, _, window, _| {
                    let activity = activity.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, _| {
                        if phase == DispatchPhase::Capture && bounds.contains(&e.position) {
                            activity.set(Instant::now());
                        }
                    });
                },
            )
            .absolute()
            .size_full()
        };

        let picture = match (&self.current, &failed) {
            // A flex box: in a block one the image's percentage height does not
            // resolve, so it takes the full width and a portrait video is cut off.
            (Some(image), _) => div()
                .absolute()
                .inset_0()
                .flex()
                .p(FLOATING_INSET)
                .child(
                    img(ImageSource::Render(image.clone()))
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element(),
            (None, Some(message)) => EmptyState::new("Cannot play this video", message.clone())
                .icon(IconName::VideoOff)
                .into_any_element(),
            (None, None) if !gate_missing => div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(Spinner::new().size(IconSize::Large).color(TextColor::Muted))
                .into_any_element(),
            _ => div().into_any_element(),
        };

        let mut layer = FloatingLayer::new();
        if !gate_missing && failed.is_none() {
            if let Some(video) = self.info.as_ref().and_then(|i| i.video.as_ref()) {
                let text = format!("{}×{} · {}", video.width, video.height, video.codec);
                layer = layer.top_start(
                    FloatingToolbar::new("video-info", "Video details")
                        .group(FloatingToolbarGroup::new().child(FloatingToolbarText::new(text))),
                );
            }
            if self.open_action {
                layer = layer.top_end(
                    FloatingToolbar::new("video-actions", "Video actions").group(
                        FloatingToolbarGroup::new()
                            .child(
                                FloatingToolbarButton::new("video-open", "Open in default app")
                                    .icon(IconName::ExternalLink)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MediaEvent::Open))),
                            )
                            .child(
                                FloatingToolbarButton::new("video-more", "More")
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
                    "video-no-device",
                    "No audio output device. Playing silently.",
                ));
            }
            let idle =
                self.playing && !self.speed_menu && self.activity.get().elapsed() > IDLE_AFTER;
            let state = self.state();
            layer = layer
                .idle(idle)
                .fade_id("video-chrome")
                .bottom(transport_bar::<Self>("video", &state, cx));
        }

        div()
            .id("video-view")
            .relative()
            .size_full()
            .bg(c.surface.editor)
            .track_focus(&self.focus)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.touch();
                    window.focus(&this.focus, cx);
                }),
            )
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                this.touch();
                if !e.keystroke.modifiers.modified()
                    && handle_key(this, &e.keystroke.key, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .child(measure)
            .child(picture)
            .child(self.gate.clone())
            .child(layer)
    }
}
