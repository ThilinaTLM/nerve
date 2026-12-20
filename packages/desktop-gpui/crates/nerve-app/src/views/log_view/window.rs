//! `LogWindow`: the async side of a log view, a port of the web's
//! `createLogWindow` (`ui-kit/…/log-view/log-window.ts`). It loads the tail
//! of a [`LogSource`], pages older lines in on request and catches up with
//! newer ones in coalesced loops, keeping at most
//! [`DEFAULT_MAX_LINES`] lines (the paging rules are `nerve_ui`'s
//! [`LogState`]). Every reload starts a new generation; answers of older
//! generations are dropped.
//!
//! A source that can push (a launch's output notices) leaves refreshing to
//! its owner, who calls [`LogWindow::refresh`]; any other live source is
//! polled, backing off while nothing arrives.

use std::rc::Rc;
use std::time::Duration;

use futures::future::LocalBoxFuture;
use gpui::{Context, EventEmitter, Task};
use nerve_ui::components::log_window::{
    DEFAULT_MAX_LINES, DEFAULT_PAGE_SIZE, LogAfterPage, LogPage, LogState,
};

pub type LogFuture<T> = LocalBoxFuture<'static, Result<T, String>>;

/// A line-oriented log the window pages through. Each method returns at
/// most `limit` lines. A source may return a line again with the same key
/// and new text (an unterminated last line that grew); the window replaces it.
pub trait LogSource {
    /// The newest lines.
    fn tail(&self, limit: usize) -> LogFuture<LogPage>;
    /// Lines immediately before `cursor`, newest last.
    fn before(&self, cursor: &str, limit: usize) -> LogFuture<LogPage>;
    /// Lines from `cursor` on.
    fn after(&self, cursor: &str, limit: usize) -> LogFuture<LogAfterPage>;
    /// Whether the source can still grow (a running process).
    fn live(&self) -> bool;
    /// The owner calls [`LogWindow::refresh`] when there may be new lines;
    /// the window then does not poll (except to retry a failure).
    fn pushed(&self) -> bool {
        false
    }
}

/// What a view of the window reacts to besides re-rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogEvent {
    /// Older lines were added in front: a reader away from the end keeps
    /// their place by skipping `added` lines.
    Prepended { added: usize },
    /// The tail was loaded again: a following view scrolls to the end.
    Reloaded,
}

impl EventEmitter<LogEvent> for LogWindow {}

/// Poll interval for live sources that cannot push.
const POLL: Duration = Duration::from_secs(1);
const MAX_POLL: Duration = Duration::from_secs(8);

enum CatchUp {
    Fetch(LogFuture<LogAfterPage>),
    Done,
    Stale,
}

enum Flow {
    Continue,
    Stop,
    Stale,
}

pub struct LogWindow {
    source: Rc<dyn LogSource>,
    state: LogState,
    loading: bool,
    loading_earlier: bool,
    earlier_error: Option<String>,
    error: Option<String>,
    /// Bumped whenever the lines change.
    revision: u64,
    generation: u64,
    /// A view shows the window; polling and catching up wait for one.
    active: bool,
    catch_up_running: bool,
    catch_up_requested: bool,
    poll_delay: Duration,
    tail_task: Option<Task<()>>,
    earlier_task: Option<Task<()>>,
    catch_up_task: Option<Task<()>>,
    poll_task: Option<Task<()>>,
}

impl LogWindow {
    pub fn new(source: Rc<dyn LogSource>) -> Self {
        Self::with_limits(source, DEFAULT_PAGE_SIZE, DEFAULT_MAX_LINES)
    }

    pub fn with_limits(source: Rc<dyn LogSource>, page_size: usize, max_lines: usize) -> Self {
        Self {
            source,
            state: LogState::new(page_size, max_lines),
            loading: false,
            loading_earlier: false,
            earlier_error: None,
            error: None,
            revision: 0,
            generation: 0,
            active: false,
            catch_up_running: false,
            catch_up_requested: false,
            poll_delay: POLL,
            tail_task: None,
            earlier_task: None,
            catch_up_task: None,
            poll_task: None,
        }
    }

    // ---------- reading ----------

    pub fn state(&self) -> &LogState {
        &self.state
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn loading_earlier(&self) -> bool {
        self.loading_earlier
    }

    /// Loading older lines failed; [`LogWindow::load_earlier`] retries.
    pub fn earlier_error(&self) -> Option<&str> {
        self.earlier_error.as_deref()
    }

    /// Loading the tail or newer lines failed; [`LogWindow::jump_to_latest`]
    /// retries.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    // ---------- actions ----------

    /// Whether a view shows the window. The first activation loads the
    /// tail; later ones catch up. Polling runs only while active.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if active == self.active {
            return;
        }
        self.active = active;
        if !active {
            self.poll_task = None;
        } else if !self.state.loaded && self.tail_task.is_none() {
            self.reload(cx);
        } else {
            self.refresh(cx);
        }
    }

    /// The reader scrolled away from the end. While held, new lines are
    /// appended only while they fit under the cap, so the lines being read
    /// are never trimmed; releasing catches up, or reloads the tail if
    /// lines were held back.
    pub fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        if held == self.state.held {
            return;
        }
        self.state.held = held;
        if held || !self.state.held_back {
            if !held {
                self.refresh(cx);
            }
            return;
        }
        // Lines were held back; the tail is closer than catching up on them.
        if self.state.following {
            self.reload(cx);
        }
    }

    /// Requests a catch-up with newer lines (coalesced).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.catch_up_requested = true;
        if !self.active
            || !self.state.loaded
            || self.loading
            || self.catch_up_running
            || !self.state.following
        {
            return;
        }
        self.run_catch_up(cx);
    }

    /// Catches up while following; otherwise (or after an error) reloads
    /// the tail.
    pub fn jump_to_latest(&mut self, cx: &mut Context<Self>) {
        if self.tail_task.is_some() {
            return;
        }
        if !self.state.loaded
            || !self.state.following
            || self.state.after_cursor.is_none()
            || self.error.is_some()
        {
            self.reload(cx);
        } else {
            self.refresh(cx);
        }
    }

    /// Reloads the tail and follows it.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.loading = true;
        self.error = None;
        self.loading_earlier = false;
        self.earlier_error = None;
        self.earlier_task = None;
        self.catch_up_task = None;
        self.catch_up_running = false;
        self.catch_up_requested = false;
        self.state.held_back = false;
        self.poll_task = None;
        cx.notify();
        let request = self.source.tail(self.state.page_size());
        self.tail_task = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |this, cx| this.tail_loaded(generation, result, cx));
        }));
    }

    fn tail_loaded(
        &mut self,
        generation: u64,
        result: Result<LogPage, String>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.generation {
            return;
        }
        self.loading = false;
        self.tail_task = None;
        let failed = result.is_err();
        match result {
            Ok(page) => {
                self.state.replace_all(page);
                self.revision += 1;
                cx.emit(LogEvent::Reloaded);
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
        // Hints that arrived while the tail loaded may describe newer lines.
        if self.catch_up_requested && !failed {
            self.run_catch_up(cx);
        } else {
            self.schedule_poll(!failed, failed, cx);
        }
    }

    /// Pages in older lines. Failures land in [`LogWindow::earlier_error`].
    pub fn load_earlier(&mut self, cx: &mut Context<Self>) {
        if self.earlier_task.is_some() || !self.state.loaded || self.loading {
            return;
        }
        let Some(cursor) = self.state.earlier_cursor().map(str::to_string) else {
            return;
        };
        let generation = self.generation;
        self.loading_earlier = true;
        self.earlier_error = None;
        cx.notify();
        let request = self.source.before(&cursor, self.state.page_size());
        self.earlier_task = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                this.loading_earlier = false;
                this.earlier_task = None;
                match result {
                    Ok(mut page) => {
                        // A page that does not move the cursor would be
                        // requested forever.
                        if page.before.as_deref() == Some(cursor.as_str()) {
                            page.before = None;
                        }
                        let outcome = this.state.prepend(page);
                        if outcome.stopped_following {
                            this.catch_up_requested = false;
                            this.poll_task = None;
                        }
                        this.revision += 1;
                        cx.emit(LogEvent::Prepended {
                            added: outcome.added,
                        });
                    }
                    Err(e) => this.earlier_error = Some(e),
                }
                cx.notify();
            });
        }));
    }

    // ---------- catching up ----------

    fn run_catch_up(&mut self, cx: &mut Context<Self>) {
        let generation = self.generation;
        self.catch_up_running = true;
        self.poll_task = None;
        self.catch_up_task = Some(cx.spawn(async move |this, cx| {
            let (mut progressed, mut failed) = (false, false);
            loop {
                let Ok(step) = this.update(cx, |this, _| this.next_catch_up(generation)) else {
                    return;
                };
                let request = match step {
                    CatchUp::Fetch(request) => request,
                    CatchUp::Done => break,
                    CatchUp::Stale => return,
                };
                let result = request.await;
                let Ok(flow) = this.update(cx, |this, cx| {
                    this.catch_up_page(generation, result, &mut progressed, &mut failed, cx)
                }) else {
                    return;
                };
                match flow {
                    Flow::Continue => {}
                    Flow::Stop => break,
                    Flow::Stale => return,
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.finish_catch_up(generation, progressed, failed, cx)
            });
        }));
    }

    fn next_catch_up(&mut self, generation: u64) -> CatchUp {
        if generation != self.generation {
            return CatchUp::Stale;
        }
        let cursor = match &self.state.after_cursor {
            Some(cursor) if self.catch_up_requested && self.state.following => cursor.clone(),
            _ => return CatchUp::Done,
        };
        self.catch_up_requested = false;
        if self.state.must_hold_back() {
            self.state.held_back = true;
            return CatchUp::Done;
        }
        CatchUp::Fetch(self.source.after(&cursor, self.state.page_size()))
    }

    fn catch_up_page(
        &mut self,
        generation: u64,
        result: Result<LogAfterPage, String>,
        progressed: &mut bool,
        failed: &mut bool,
        cx: &mut Context<Self>,
    ) -> Flow {
        if generation != self.generation {
            return Flow::Stale;
        }
        let page = match result {
            Ok(page) => page,
            Err(e) => {
                *failed = true;
                self.error = Some(e);
                cx.notify();
                return Flow::Stop;
            }
        };
        if !self.state.following {
            return Flow::Stop;
        }
        let (after, more) = (page.page.after.clone(), page.more);
        let changed = self.state.append(page);
        *progressed |= changed;
        self.state.after_cursor = Some(after);
        let recovered = self.error.take().is_some();
        if changed || recovered {
            if changed {
                self.revision += 1;
            }
            cx.notify();
        }
        if more {
            self.catch_up_requested = true;
        }
        Flow::Continue
    }

    fn finish_catch_up(
        &mut self,
        generation: u64,
        progressed: bool,
        failed: bool,
        cx: &mut Context<Self>,
    ) {
        if generation != self.generation {
            return;
        }
        self.catch_up_running = false;
        if !failed && self.catch_up_requested && self.state.following {
            self.run_catch_up(cx);
        } else {
            self.schedule_poll(progressed, failed, cx);
        }
    }

    fn schedule_poll(&mut self, progressed: bool, failed: bool, cx: &mut Context<Self>) {
        self.poll_task = None;
        // Arriving lines reset the interval; idle polls and failures back off.
        self.poll_delay = if progressed {
            POLL
        } else {
            (self.poll_delay * 2).min(MAX_POLL)
        };
        if !self.active || !self.state.following {
            return;
        }
        // Pushed sources notify; poll them only to retry a failure.
        if !failed && (!self.state.loaded || self.source.pushed() || !self.source.live()) {
            return;
        }
        let delay = self.poll_delay;
        self.poll_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                this.poll_task = None;
                if !this.state.loaded || this.state.after_cursor.is_none() {
                    this.reload(cx);
                } else {
                    this.refresh(cx);
                }
            });
        }));
    }
}
