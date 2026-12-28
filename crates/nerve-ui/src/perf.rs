//! Performance trace for agents and developers (cargo feature `perf`).
//!
//! With the feature on and `NERVE_GPUI_PERF=<file>` set, [`start`] appends one
//! JSON object per line to the file, flushed every [`FLUSH_INTERVAL`]:
//!
//! - `{"k":"start","pid":..,"unix_ms":..}` once.
//! - `{"k":"draw","t":ms,"ms":..,"rl":..,"pp":..,"pt":..,"inv":n,"ri":ms?}`: one
//!   window draw (request-layout, prepaint and paint phases, invalidations
//!   coalesced into it, display refresh interval).
//! - `{"k":"view","t":..,"n":"TranscriptView","p":"request_layout","ms":..}`: one
//!   view phase whose own work took at least 0.5 ms (GPUI's floor).
//! - `{"k":"task","t":..,"loc":"nerve-app/src/hub.rs:540","ms":..}`, `"action"`
//!   (`n`), `"input"` (`n`, `inv`): main-thread work of at least [`SLOW_WORK`].
//! - `{"k":"tick","t":..,"polls":n,"poll_ms":..,"r":{view:n},"c":{counter:n}}`:
//!   per flush, the count and time of shorter task polls, renders per view
//!   ([`perf_rendered!`]) and named counters ([`perf_count!`]).
//! - `{"k":"lost","n":..}`: journal entries overwritten before a flush.
//!
//! `t` is milliseconds since [`start`]. The nerve-qa skill's `uidriver.py perf`
//! commands summarize the file. Without the feature the macros expand to
//! nothing and none of this is compiled.

/// Counts one render of the enclosing view (`Self`); call it first in
/// `Render::render`. Expands to nothing without the `render-count` feature,
/// which `perf` includes.
#[cfg(feature = "render-count")]
#[macro_export]
macro_rules! perf_rendered {
    () => {
        $crate::perf::rendered(::std::any::type_name::<Self>())
    };
    ($name:expr) => {
        $crate::perf::rendered($name)
    };
}

/// Counts one render of the enclosing view (`Self`); call it first in
/// `Render::render`. Expands to nothing without the `render-count` feature,
/// which `perf` includes.
#[cfg(not(feature = "render-count"))]
#[macro_export]
macro_rules! perf_rendered {
    () => {};
    ($name:expr) => {};
}

/// Counts one occurrence of a named event (`&str`), reported per flush.
/// Expands to nothing (the argument is not evaluated) without the feature.
#[cfg(feature = "perf")]
#[macro_export]
macro_rules! perf_count {
    ($name:expr) => {
        $crate::perf::count($name)
    };
}

/// Counts one occurrence of a named event (`&str`), reported per flush.
/// Expands to nothing (the argument is not evaluated) without the feature.
#[cfg(not(feature = "perf"))]
#[macro_export]
macro_rules! perf_count {
    ($name:expr) => {};
}

#[cfg(feature = "render-count")]
pub use counts::*;
#[cfg(feature = "perf")]
pub use imp::*;

#[cfg(feature = "render-count")]
mod counts {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static RENDERS: RefCell<HashMap<&'static str, u32>> = RefCell::default();
    }

    /// Counts one render of the view type `name`; use [`perf_rendered!`].
    pub fn rendered(name: &'static str) {
        RENDERS.with(|r| *r.borrow_mut().entry(name).or_default() += 1);
    }

    /// The renders per view type name on this thread since the last call.
    pub fn take_render_counts() -> HashMap<&'static str, u32> {
        RENDERS.with(RefCell::take)
    }
}

#[cfg(feature = "perf")]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::fs::File;
    use std::io::{BufWriter, Write};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use gpui::App;
    use gpui::profiler::journal::{ForegroundEvent, ForegroundJournalEntry};
    use serde_json::{Map, Value, json};

    /// How often the journal is drained into the file.
    pub const FLUSH_INTERVAL: Duration = Duration::from_millis(250);
    /// Task polls, actions and inputs at least this long get their own line.
    pub const SLOW_WORK: Duration = Duration::from_millis(1);

    struct Trace {
        out: BufWriter<File>,
        origin: Instant,
        counts: HashMap<String, u32>,
        names: HashMap<&'static str, String>,
    }

    thread_local! {
        static ON: Cell<bool> = const { Cell::new(false) };
        static TRACE: RefCell<Option<Trace>> = const { RefCell::new(None) };
    }

    /// Whether tracing is on (on the main thread).
    pub fn enabled() -> bool {
        ON.with(Cell::get)
    }

    /// Counts one named event; use [`perf_count!`].
    pub fn count(name: &str) {
        if enabled() {
            TRACE.with(|t| {
                if let Some(t) = t.borrow_mut().as_mut() {
                    match t.counts.get_mut(name) {
                        Some(n) => *n += 1,
                        None => {
                            t.counts.insert(name.to_owned(), 1);
                        }
                    }
                }
            });
        }
    }

    /// Writes one record now; `fields` must be a JSON object. `k` and `t`
    /// are added. Does nothing while tracing is off.
    pub fn record(kind: &str, fields: Value) {
        TRACE.with(|t| {
            if let Some(t) = t.borrow_mut().as_mut() {
                let at = t.origin.elapsed();
                let mut obj = match fields {
                    Value::Object(obj) => obj,
                    _ => Map::new(),
                };
                obj.insert("k".into(), kind.into());
                obj.insert("t".into(), ms(at).into());
                t.line(&Value::Object(obj));
            }
        });
    }

    /// Starts tracing to `$NERVE_GPUI_PERF` when it is set; call once on the
    /// main thread before opening windows.
    pub fn start(cx: &mut App) {
        let Some(path) = std::env::var_os("NERVE_GPUI_PERF").filter(|p| !p.is_empty()) else {
            return;
        };
        let file = match File::options().create(true).append(true).open(&path) {
            Ok(file) => file,
            Err(error) => {
                tracing::error!("perf: cannot open {}: {error}", path.to_string_lossy());
                return;
            }
        };
        gpui::profiler::set_trace_enabled(true);
        let origin = Instant::now();
        let mut trace = Trace {
            out: BufWriter::new(file),
            origin,
            counts: HashMap::new(),
            names: HashMap::new(),
        };
        let unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        trace.line(&json!({"k": "start", "pid": std::process::id(), "unix_ms": unix_ms}));
        let _ = trace.out.flush();
        TRACE.with(|t| *t.borrow_mut() = Some(trace));
        ON.with(|on| on.set(true));
        tracing::info!("perf: tracing to {}", path.to_string_lossy());

        let mut collector = cx.foreground_journal().collector();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(FLUSH_INTERVAL).await;
                let drained = collector.collect_unseen();
                TRACE.with(|t| {
                    if let Some(t) = t.borrow_mut().as_mut() {
                        t.flush(drained.entries, drained.lost);
                    }
                });
            }
        })
        .detach();
    }

    impl Trace {
        fn line(&mut self, value: &Value) {
            let _ = serde_json::to_writer(&mut self.out, value);
            let _ = self.out.write_all(b"\n");
        }

        fn t(&self, at: Instant) -> f64 {
            ms(at.saturating_duration_since(self.origin))
        }

        fn name(&mut self, type_name: &'static str) -> String {
            self.names
                .entry(type_name)
                .or_insert_with(|| short_type_name(type_name))
                .clone()
        }

        fn flush(&mut self, entries: Vec<ForegroundJournalEntry>, lost: u64) {
            let mut polls = 0u64;
            let mut poll_time = Duration::ZERO;
            for entry in entries {
                let ForegroundJournalEntry::Event(event) = entry else {
                    continue;
                };
                match event {
                    ForegroundEvent::Draw(f) => {
                        let mut v = json!({
                            "k": "draw",
                            "t": self.t(f.draw_start),
                            "ms": ms(f.draw_end.saturating_duration_since(f.draw_start)),
                            "rl": ms(f.phases.request_layout),
                            "pp": ms(f.phases.prepaint),
                            "pt": ms(f.phases.paint),
                            "inv": f.invalidations,
                        });
                        if let Some(ri) = f.refresh_interval {
                            v["ri"] = ms(ri).into();
                        }
                        self.line(&v);
                    }
                    ForegroundEvent::View(view) => {
                        let v = json!({
                            "k": "view",
                            "t": self.t(view.start),
                            "n": self.name(view.name),
                            "p": view.phase.as_str(),
                            "ms": ms(view.self_duration),
                        });
                        self.line(&v);
                    }
                    ForegroundEvent::TaskPoll(task) => {
                        let took = task.poll_duration();
                        if took >= SLOW_WORK {
                            let loc = format!(
                                "{}:{}",
                                short_path(task.location.file()),
                                task.location.line()
                            );
                            let v = json!({"k": "task", "t": self.t(task.start), "loc": loc, "ms": ms(took)});
                            self.line(&v);
                        } else {
                            polls += 1;
                            poll_time += took;
                        }
                    }
                    ForegroundEvent::SmallPolls(flush) => {
                        polls += flush.summary.count;
                        poll_time += flush.summary.total;
                    }
                    ForegroundEvent::Action(action) => {
                        let took = action.end.saturating_duration_since(action.start);
                        if took >= SLOW_WORK {
                            let v = json!({"k": "action", "t": self.t(action.start), "n": action.name, "ms": ms(took)});
                            self.line(&v);
                        }
                    }
                    ForegroundEvent::Input(input) => {
                        let took = input.end.saturating_duration_since(input.start);
                        if took >= SLOW_WORK {
                            let v = json!({
                                "k": "input",
                                "t": self.t(input.start),
                                "n": input.kind,
                                "ms": ms(took),
                                "inv": input.caused_invalidation,
                            });
                            self.line(&v);
                        }
                    }
                    ForegroundEvent::Present(_) => {}
                }
            }
            if lost > 0 {
                self.line(&json!({"k": "lost", "t": self.t(Instant::now()), "n": lost}));
            }
            let renders = super::take_render_counts();
            let counts = std::mem::take(&mut self.counts);
            if polls > 0 || !renders.is_empty() || !counts.is_empty() {
                let mut r = Map::new();
                for (name, n) in renders {
                    let short = self.name(name);
                    let slot = r.entry(short).or_insert(Value::from(0u32));
                    *slot = Value::from(slot.as_u64().unwrap_or(0) + u64::from(n));
                }
                let v = json!({
                    "k": "tick",
                    "t": self.t(Instant::now()),
                    "polls": polls,
                    "poll_ms": ms(poll_time),
                    "r": r,
                    "c": counts,
                });
                self.line(&v);
            }
            let _ = self.out.flush();
        }
    }

    fn ms(d: Duration) -> f64 {
        (d.as_secs_f64() * 1e6).round() / 1e3
    }

    /// `crates/nerve-app/src/hub.rs` → `nerve-app/src/hub.rs`; a registry
    /// path keeps `<crate>-<version>/…`.
    pub fn short_path(file: &str) -> &str {
        for marker in ["/crates/", "crates/"] {
            if let Some(i) = file.rfind(marker) {
                let rest = &file[i + marker.len()..];
                if !rest.starts_with("io-") {
                    return rest;
                }
            }
        }
        if let Some(i) = file.find("index.crates.io-") {
            let rest = &file[i..];
            if let Some(j) = rest.find('/') {
                return &rest[j + 1..];
            }
        }
        file
    }

    /// Drops module paths from a type name, generics included:
    /// `a::b::Picker<c::Delegate>` → `Picker<Delegate>`.
    pub fn short_type_name(name: &str) -> String {
        let mut out = String::with_capacity(name.len());
        let mut segment = String::new();
        for ch in name.chars() {
            match ch {
                ':' => segment.clear(),
                '<' | '>' | ',' | ' ' | '(' | ')' | '[' | ']' | '&' | ';' => {
                    out.push_str(&segment);
                    segment.clear();
                    out.push(ch);
                }
                _ => segment.push(ch),
            }
        }
        out.push_str(&segment);
        out
    }
}

#[cfg(all(test, feature = "perf"))]
#[path = "tests/perf.rs"]
mod tests;
