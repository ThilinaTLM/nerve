//! Times a conversation load (snapshot fetch, history fetch, reduction, first
//! paint) into the performance trace as one `{"k":"load",…}` record
//! (`nerve_ui::perf`, cargo feature `perf`). A no-op without the feature.

#[cfg(feature = "perf")]
use std::time::Duration;
#[cfg(feature = "perf")]
use web_time::Instant;

#[cfg(feature = "perf")]
pub struct LoadTiming {
    started: Instant,
    marks: Vec<(&'static str, Duration, Option<usize>)>,
    last: Instant,
}

#[cfg(feature = "perf")]
impl LoadTiming {
    pub fn start() -> Self {
        let now = Instant::now();
        Self {
            started: now,
            marks: Vec::new(),
            last: now,
        }
    }

    fn mark(&mut self, name: &'static str, count: Option<usize>) {
        let now = Instant::now();
        self.marks.push((name, now - self.last, count));
        self.last = now;
    }

    pub fn snapshot_fetched(&mut self) {
        self.mark("snapshot", None);
    }

    /// The newest page is there and is shown while the rest loads.
    pub fn first_page_fetched(&mut self) {
        self.mark("page", None);
    }

    pub fn history_fetched(&mut self, events: usize) {
        self.mark("history", Some(events));
    }

    pub fn reduced(&mut self, rows: usize) {
        self.mark("reduce", Some(rows));
        // The first paint is measured from here.
        self.last = Instant::now();
    }

    /// Records the load; call after the first frame.
    pub fn first_paint(mut self) {
        if !nerve_ui::perf::enabled() {
            return;
        }
        self.mark("paint", None);
        let ms = |d: Duration| (d.as_secs_f64() * 1e6).round() / 1e3;
        let mut fields = serde_json::Map::new();
        for (name, took, count) in &self.marks {
            fields.insert(format!("{name}_ms"), ms(*took).into());
            if let Some(count) = count {
                let key = if *name == "history" { "events" } else { "rows" };
                fields.insert(key.into(), (*count).into());
            }
        }
        fields.insert("ms".into(), ms(self.started.elapsed()).into());
        nerve_ui::perf::record("load", fields.into());
    }
}

/// Without the `perf` feature every call compiles to nothing.
#[cfg(not(feature = "perf"))]
pub struct LoadTiming;

#[cfg(not(feature = "perf"))]
impl LoadTiming {
    pub fn start() -> Self {
        Self
    }
    pub fn snapshot_fetched(&mut self) {}
    pub fn first_page_fetched(&mut self) {}
    pub fn history_fetched(&mut self, _events: usize) {}
    pub fn reduced(&mut self, _rows: usize) {}
    pub fn first_paint(self) {}
}
