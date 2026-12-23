//! "Jump to latest", shared between a transcript and the composer. The
//! transcript's `ScrollController` decides when it is offered; the button
//! lives in the composer's activity island, as on the web. The workspace
//! hands the active transcript's `LatestLink` to the composer, which shows
//! `shown` and emits `JumpToLatest` back on click.

use gpui::{Context, EventEmitter};

/// The composer asked the transcript to jump to its end.
pub struct JumpToLatest;

#[derive(Default)]
pub struct LatestLink {
    shown: bool,
}

impl EventEmitter<JumpToLatest> for LatestLink {}

impl LatestLink {
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Set by the transcript; observers re-render on a change.
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown != shown {
            self.shown = shown;
            cx.notify();
        }
    }

    pub fn jump(&mut self, cx: &mut Context<Self>) {
        cx.emit(JumpToLatest);
    }
}
