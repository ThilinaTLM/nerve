//! Enter and exit for keyed children, and a crossfade for content swaps.
//!
//! GPUI elements cannot be cloned or kept after the owner stops rendering
//! them, so an exiting child stays rendered by its owner: `Presence` runs the
//! exit (fade, optionally collapse) and reports `on_exited`; `PresenceList`
//! keeps removed items until then.

use std::collections::HashSet;
use std::hash::Hash;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, ParentElement, RenderOnce, StyleRefinement,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use super::size::AnimatedSize;
use super::tokens::{CROSSFADE, EASE_IN, ENTER, MotionProfile, STANDARD};

type ExitedHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The pure enter/exit timeline of one child.
#[derive(Debug, Default)]
pub struct PresenceState {
    entered_at: Option<Instant>,
    exit_at: Option<Instant>,
    exited_notified: bool,
}

/// What a frame renders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresenceFrame {
    pub opacity: f32,
    /// Downward offset in pixels (the entrance rise: 4, 2 or 0 px by profile).
    pub rise: f32,
    /// A further frame is needed.
    pub animating: bool,
    /// The exit fade has finished; true on every frame afterwards.
    pub faded_out: bool,
    /// First frame on which the exit has finished.
    pub just_exited: bool,
}

impl PresenceState {
    pub fn frame(
        &mut self,
        now: Instant,
        present: bool,
        enter: bool,
        profile: MotionProfile,
        delay: Duration,
        reduce_motion: bool,
    ) -> PresenceFrame {
        let enter_dur = profile.enter();
        let exit_dur = profile.exit();
        let entered_at = *self.entered_at.get_or_insert_with(|| {
            if enter && !reduce_motion {
                now + delay
            } else {
                // Already entered: remounts never replay.
                now.checked_sub(enter_dur).unwrap_or(now)
            }
        });
        match (present, self.exit_at) {
            (false, None) => self.exit_at = Some(now),
            (true, Some(_)) => {
                self.exit_at = None;
                self.exited_notified = false;
            }
            _ => {}
        }
        let progress = |from: Instant, duration: Duration| {
            if reduce_motion || duration.is_zero() {
                1.
            } else {
                (now.saturating_duration_since(from).as_secs_f32() / duration.as_secs_f32())
                    .clamp(0., 1.)
            }
        };
        let entering = if now < entered_at {
            0.
        } else {
            progress(entered_at, enter_dur)
        };
        let leaving = self.exit_at.map(|at| progress(at, exit_dur));
        let enter_e = ENTER.ease(entering);
        let opacity = enter_e * (1. - leaving.map_or(0., |p| EASE_IN.ease(p)));
        let faded_out = leaving.is_some_and(|p| p >= 1.);
        let just_exited = faded_out && !self.exited_notified;
        self.exited_notified |= faded_out;
        PresenceFrame {
            opacity,
            rise: (1. - enter_e) * profile.enter_rise(),
            animating: now < entered_at || entering < 1. || leaving.is_some_and(|p| p < 1.),
            faded_out,
            just_exited,
        }
    }
}

/// A child that enters with opacity and a rise (4 px, less in bursts) and, once `present` goes
/// false, fades out (and, with `collapse`, springs its height to zero) before
/// calling `on_exited`, where the owner drops it.
#[derive(IntoElement)]
pub struct Presence {
    id: ElementId,
    present: bool,
    enter: bool,
    collapse: bool,
    profile: MotionProfile,
    delay: Duration,
    on_exited: Option<ExitedHandler>,
    outer: Div,
}

impl Presence {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            present: true,
            enter: true,
            collapse: false,
            profile: MotionProfile::Standard,
            delay: Duration::ZERO,
            on_exited: None,
            outer: div(),
        }
    }

    pub fn present(mut self, present: bool) -> Self {
        self.present = present;
        self
    }

    /// Play the entrance when first rendered (default). Rows from history
    /// pass false.
    pub fn enter(mut self, enter: bool) -> Self {
        self.enter = enter;
        self
    }

    /// Spring the height to zero while exiting.
    pub fn collapse(mut self, collapse: bool) -> Self {
        self.collapse = collapse;
        self
    }

    /// From `MotionBudget`: a denser burst gets shorter or no motion.
    pub fn profile(mut self, profile: MotionProfile) -> Self {
        self.profile = profile;
        self
    }

    /// Entrance start delay (the budget's stagger).
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn on_exited(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_exited = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Presence {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.outer.extend(elements);
    }
}

impl Styled for Presence {
    fn style(&mut self) -> &mut StyleRefinement {
        self.outer.style()
    }
}

impl RenderOnce for Presence {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| PresenceState::default());
        let now = cx.background_executor().now();
        let reduce_motion = cx.reduce_motion();
        let frame = state.update(cx, |state, _| {
            state.frame(
                now,
                self.present,
                self.enter,
                self.profile,
                self.delay,
                reduce_motion,
            )
        });
        if frame.animating {
            window.request_animation_frame();
        }
        if frame.just_exited
            && !self.collapse
            && let Some(handler) = self.on_exited.clone()
        {
            window.defer(cx, move |window, cx| handler(window, cx));
        }
        let body = self
            .outer
            .relative()
            .top(px(frame.rise))
            .opacity(frame.opacity);
        if !self.collapse {
            return body.into_any_element();
        }
        let exiting = !self.present;
        let mut size = AnimatedSize::new((self.id, "size"))
            .collapsed(exiting)
            .profile(self.profile);
        if let Some(handler) = self.on_exited {
            size = size.on_settled(move |window, cx| {
                // Only the collapse to zero is an exit.
                if exiting {
                    handler(window, cx);
                }
            });
        }
        size.child(body).into_any_element()
    }
}

/// Items the owner renders, keeping removed ones until their exit finishes.
#[derive(Clone, Debug)]
pub struct PresenceList<K, T> {
    items: Vec<(K, T, bool)>,
}

impl<K, T> Default for PresenceList<K, T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<K: Clone + Eq + Hash, T> PresenceList<K, T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the live items. Items no longer present stay, marked exiting,
    /// right after the item that preceded them, until `finish`.
    pub fn set(&mut self, live: Vec<(K, T)>) {
        let live_keys: HashSet<K> = live.iter().map(|(key, _)| key.clone()).collect();
        let mut next: Vec<(K, T, bool)> = live
            .into_iter()
            .map(|(key, item)| (key, item, true))
            .collect();
        let mut anchor: Option<K> = None;
        for (key, item, _) in std::mem::take(&mut self.items) {
            if live_keys.contains(&key) {
                anchor = Some(key);
                continue;
            }
            let at = anchor
                .as_ref()
                .and_then(|anchor| next.iter().position(|(k, ..)| k == anchor))
                .map_or(0, |position| position + 1);
            anchor = Some(key.clone());
            next.insert(at, (key, item, false));
        }
        self.items = next;
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &T, bool)> {
        self.items
            .iter()
            .map(|(key, item, present)| (key, item, *present))
    }

    /// Drop an exited item (from `Presence::on_exited`).
    pub fn finish(&mut self, key: &K) {
        self.items.retain(|(k, _, present)| *present || k != key);
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// The timeline of a content swap.
#[derive(Debug)]
pub struct CrossfadeState<K> {
    current: Option<K>,
    previous: Option<K>,
    changed_at: Option<Instant>,
}

impl<K> Default for CrossfadeState<K> {
    fn default() -> Self {
        Self {
            current: None,
            previous: None,
            changed_at: None,
        }
    }
}

/// Opacities of the outgoing and incoming content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrossfadeFrame {
    pub incoming: f32,
    pub outgoing: f32,
    pub animating: bool,
}

impl<K: Clone + PartialEq> CrossfadeState<K> {
    /// The key the outgoing content shows, while a swap runs.
    pub fn previous(&self) -> Option<&K> {
        self.previous.as_ref()
    }

    pub fn frame(&mut self, now: Instant, key: &K, reduce_motion: bool) -> CrossfadeFrame {
        if self.current.as_ref() != Some(key) {
            self.previous = self.current.take();
            self.current = Some(key.clone());
            self.changed_at = self.previous.is_some().then_some(now);
        }
        let progress = match self.changed_at {
            Some(at) if !reduce_motion => (now.saturating_duration_since(at).as_secs_f32()
                / CROSSFADE.as_secs_f32())
            .clamp(0., 1.),
            _ => 1.,
        };
        if progress >= 1. {
            self.previous = None;
            self.changed_at = None;
        }
        let eased = STANDARD.ease(progress);
        CrossfadeFrame {
            incoming: eased,
            outgoing: 1. - eased,
            animating: progress < 1.,
        }
    }
}

type SkinRenderer<K> = Rc<dyn Fn(&K, &mut Window, &mut App) -> AnyElement>;

/// Content that crossfades (180 ms) when `key` changes: the outgoing skin
/// fades out over the incoming one, which sets the size. `render` builds the
/// content for a key, so the outgoing one can still be drawn.
#[derive(IntoElement)]
pub struct Crossfade<K: Clone + PartialEq + 'static> {
    id: ElementId,
    key: K,
    render: SkinRenderer<K>,
    outer: Div,
}

impl<K: Clone + PartialEq + 'static> Crossfade<K> {
    pub fn new(
        id: impl Into<ElementId>,
        key: K,
        render: impl Fn(&K, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            key,
            render: Rc::new(render),
            outer: div().relative(),
        }
    }
}

impl<K: Clone + PartialEq + 'static> Styled for Crossfade<K> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.outer.style()
    }
}

impl<K: Clone + PartialEq + 'static> RenderOnce for Crossfade<K> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| CrossfadeState::<K>::default());
        let now = cx.background_executor().now();
        let reduce_motion = cx.reduce_motion();
        let (frame, previous) = state.update(cx, |state, _| {
            let frame = state.frame(now, &self.key, reduce_motion);
            (frame, state.previous().cloned())
        });
        if frame.animating {
            window.request_animation_frame();
        }
        let incoming = (self.render)(&self.key, window, cx);
        let outgoing = previous.map(|key| (self.render)(&key, window, cx));
        self.outer
            .child(div().opacity(frame.incoming).child(incoming))
            .when_some(outgoing, |el, outgoing| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .opacity(frame.outgoing)
                        .child(outgoing),
                )
            })
    }
}

#[cfg(test)]
#[path = "tests/presence.rs"]
mod tests;
