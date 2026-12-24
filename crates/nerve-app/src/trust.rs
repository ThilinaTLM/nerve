//! The decision states of configuration items and the controls every surface
//! shows them with (the web's `trust-state.ts`, `TrustStateBadge` and
//! `TrustDecisionActions`).

use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nerve_client::contracts::TrustState;
use nerve_ui::prelude::*;

/// The one name of each decision state, on every surface.
pub fn label(state: TrustState) -> &'static str {
    match state {
        TrustState::NeedsReview => "Needs review",
        TrustState::Trusted => "Trusted",
        TrustState::Declined => "Declined",
    }
}

/// Only an undecided item asks for attention; a decline is the user's
/// choice, so it stays quiet.
pub fn tone(state: TrustState) -> Tone {
    match state {
        TrustState::NeedsReview => Tone::Warning,
        TrustState::Trusted => Tone::Success,
        TrustState::Declined => Tone::Neutral,
    }
}

/// What the state means for the item, for a badge's tooltip.
pub fn tip(state: TrustState, changed_since_decision: bool) -> &'static str {
    match (state, changed_since_decision) {
        (TrustState::NeedsReview, true) => {
            "Changed since you trusted it. Not used until you review it again."
        }
        (TrustState::NeedsReview, false) => "Not used until you review and trust it.",
        (TrustState::Trusted, _) => {
            "You trusted this exact content. Edits made in Nerve keep it trusted; any other change \
             asks again."
        }
        (TrustState::Declined, true) => {
            "You declined it, and it changed since. It stays off until you review and trust it."
        }
        (TrustState::Declined, false) => {
            "You declined it. It stays off until you review and trust it."
        }
    }
}

/// The decision state as a badge, explained on hover.
#[derive(IntoElement)]
pub struct TrustStateBadge {
    id: ElementId,
    state: TrustState,
    changed: bool,
}

impl TrustStateBadge {
    pub fn new(id: impl Into<ElementId>, state: TrustState) -> Self {
        Self {
            id: id.into(),
            state,
            changed: false,
        }
    }

    /// The content differs from the one decided on; only changes the tooltip.
    pub fn changed(mut self, changed: bool) -> Self {
        self.changed = changed;
        self
    }
}

impl RenderOnce for TrustStateBadge {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .id(self.id)
            .flex_none()
            .child(Badge::new(label(self.state)).tone(tone(self.state)))
            .tooltip(Tooltip::text(tip(self.state, self.changed)))
    }
}

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The one set of decision buttons: Needs review offers Decline and Trust,
/// Declined only Trust, Trusted Revoke (which declines). The dialog adds Not
/// now. A button without a handler is left out.
#[derive(IntoElement)]
pub struct TrustDecisionActions {
    id: SharedString,
    state: TrustState,
    busy: bool,
    size: ControlSize,
    skip: Option<Handler>,
    decline: Option<Handler>,
    trust: Option<Handler>,
    revoke: Option<Handler>,
}

impl TrustDecisionActions {
    pub fn new(id: impl Into<SharedString>, state: TrustState) -> Self {
        Self {
            id: id.into(),
            state,
            busy: false,
            size: ControlSize::Small,
            skip: None,
            decline: None,
            trust: None,
            revoke: None,
        }
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Not now: leaves the item as it is.
    pub fn on_skip(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.skip = Some(Rc::new(f));
        self
    }

    pub fn on_decline(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.decline = Some(Rc::new(f));
        self
    }

    pub fn on_trust(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.trust = Some(Rc::new(f));
        self
    }

    /// Withdraws trust; the item becomes Declined.
    pub fn on_revoke(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.revoke = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TrustDecisionActions {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (busy, size) = (self.busy, self.size);
        let button = |name: &'static str, style: ButtonStyle, handler: Handler| {
            Button::new(SharedString::from(format!("{}-{name}", self.id)), name)
                .style(style)
                .size(size)
                .disabled(busy)
                .on_click(move |_, window, cx| handler(window, cx))
        };
        let trusted = self.state == TrustState::Trusted;
        let waiting = self.state == TrustState::NeedsReview;
        h_flex()
            .flex_none()
            .gap_1p5()
            .when_some(self.skip.filter(|_| !trusted), |el, f| {
                el.child(button("Not now", ButtonStyle::Outlined, f))
            })
            .when_some(self.revoke.filter(|_| trusted), |el, f| {
                el.child(button("Revoke", ButtonStyle::Outlined, f))
            })
            .when_some(self.decline.filter(|_| waiting), |el, f| {
                el.child(button("Decline", ButtonStyle::Outlined, f))
            })
            .when_some(self.trust.filter(|_| !trusted), |el, f| {
                el.child(button("Trust", ButtonStyle::Solid, f))
            })
    }
}
