//! `NERVE_GPUI_FRAME_STATS=1`: logs the draw time (p50, p95, max), draws per
//! second and transcript renders per second every two seconds.
//!
//! A draw is measured from the root element's layout request (which renders
//! the dirty views) to the end of its paint, so it covers layout, prepaint and
//! paint of the whole window but not the GPU submit.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyView, App, Bounds, Context, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Render, Window,
};

/// How often the statistics are logged.
const REPORT_INTERVAL: Duration = Duration::from_secs(2);

pub fn enabled() -> bool {
    std::env::var_os("NERVE_GPUI_FRAME_STATS").is_some_and(|v| v != "0")
}

#[derive(Default)]
struct Counters {
    draws: Vec<f32>,
    transcript_renders: u64,
    row_renders: u64,
    animation_frames: u64,
    first_draw_logged: bool,
}

thread_local! {
    static COUNTERS: RefCell<Counters> = RefCell::new(Counters::default());
}

/// Counts one `TranscriptView::render` (no-op unless statistics are on).
pub fn count_transcript_render() {
    COUNTERS.with(|c| c.borrow_mut().transcript_renders += 1);
}

/// Counts one animation frame requested by the transcript.
pub fn count_animation_frame() {
    COUNTERS.with(|c| c.borrow_mut().animation_frames += 1);
}

/// Counts one row built for the list.
pub fn count_row_render() {
    COUNTERS.with(|c| c.borrow_mut().row_renders += 1);
}

/// The window's root view: shows `child`, timing its draws when statistics
/// are on, and logs them every [`REPORT_INTERVAL`].
pub struct StatsRoot {
    child: AnyView,
    enabled: bool,
}

impl StatsRoot {
    pub fn new(child: impl Into<AnyView>, cx: &mut Context<Self>) -> Self {
        let enabled = enabled();
        if enabled {
            cx.spawn(async move |_, cx| {
                let mut since = Instant::now();
                loop {
                    cx.background_executor().timer(REPORT_INTERVAL).await;
                    let now = Instant::now();
                    report(now - since);
                    since = now;
                }
            })
            .detach();
        }
        Self {
            child: child.into(),
            enabled,
        }
    }
}

impl Render for StatsRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let child = self.child.clone();
        if self.enabled {
            FrameProbe(Some(child.into_any_element())).into_any_element()
        } else {
            child.into_any_element()
        }
    }
}

fn report(elapsed: Duration) {
    let (mut draws, transcript, rows, anim) = COUNTERS.with(|c| {
        let mut c = c.borrow_mut();
        (
            std::mem::take(&mut c.draws),
            std::mem::take(&mut c.transcript_renders),
            std::mem::take(&mut c.row_renders),
            std::mem::take(&mut c.animation_frames),
        )
    });
    let secs = elapsed.as_secs_f64();
    draws.sort_by(f32::total_cmp);
    let at = |q: f64| {
        draws
            .get(((draws.len() as f64 * q) as usize).min(draws.len().saturating_sub(1)))
            .copied()
            .unwrap_or(0.)
    };
    eprintln!(
        "frame-stats: draws {:.1}/s  p50 {:.2} ms  p95 {:.2} ms  max {:.2} ms  | transcript renders {:.1}/s  rows built {:.1}/s  animation frames requested {:.1}/s",
        draws.len() as f64 / secs,
        at(0.5),
        at(0.95),
        draws.last().copied().unwrap_or(0.),
        transcript as f64 / secs,
        rows as f64 / secs,
        anim as f64 / secs,
    );
}

/// Wraps the root element and records how long the window took to draw it.
struct FrameProbe(Option<AnyElement>);

impl Element for FrameProbe {
    type RequestLayoutState = Instant;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Instant) {
        let start = Instant::now();
        let layout = self
            .0
            .as_mut()
            .map(|child| child.request_layout(window, cx))
            .expect("the probe has a child");
        (layout, start)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Instant,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = self.0.as_mut() {
            child.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        start: &mut Instant,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = self.0.as_mut() {
            child.paint(window, cx);
        }
        let ms = start.elapsed().as_secs_f32() * 1000.;
        COUNTERS.with(|c| {
            if c.borrow().first_draw_logged {
                return;
            }
            c.borrow_mut().first_draw_logged = true;
            eprintln!("frame-stats: first draw {ms:.2} ms");
        });
        COUNTERS.with(|c| c.borrow_mut().draws.push(ms));
    }
}

/// Times a conversation load: snapshot fetch, history fetch, reduction and
/// first paint. Logged once, when the transcript first paints.
pub struct LoadTiming {
    enabled: bool,
    started: Instant,
    marks: Vec<(&'static str, Duration, String)>,
    last: Instant,
}

impl LoadTiming {
    pub fn start() -> Self {
        let now = Instant::now();
        Self {
            enabled: enabled(),
            started: now,
            marks: Vec::new(),
            last: now,
        }
    }

    fn mark(&mut self, name: &'static str, detail: String) {
        let now = Instant::now();
        self.marks.push((name, now - self.last, detail));
        self.last = now;
    }

    pub fn snapshot_fetched(&mut self) {
        self.mark("snapshot fetch", String::new());
    }

    pub fn history_fetched(&mut self, events: usize) {
        self.mark("history fetch", format!("{events} events"));
    }

    pub fn reduced(&mut self, rows: usize) {
        self.mark("reduction", format!("{rows} rows"));
        // The first paint is measured from here.
        self.last = Instant::now();
    }

    /// Logs the load when statistics are on; call after the first frame.
    pub fn first_paint(mut self) {
        if !self.enabled {
            return;
        }
        self.mark("first paint", String::new());
        let parts: Vec<String> = self
            .marks
            .iter()
            .map(|(name, took, detail)| {
                let ms = took.as_secs_f64() * 1000.;
                if detail.is_empty() {
                    format!("{name} {ms:.1} ms")
                } else {
                    format!("{name} {ms:.1} ms ({detail})")
                }
            })
            .collect();
        eprintln!(
            "load-timing: {}  | total {:.1} ms",
            parts.join(", "),
            self.started.elapsed().as_secs_f64() * 1000.
        );
    }
}
