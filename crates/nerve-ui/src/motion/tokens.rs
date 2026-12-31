//! Durations, profiles and easings (`ui-kit/src/styles/theme.css`
//! `--motion-*`). Call sites use these names, never literals.

use std::time::Duration;

use super::easing::CubicBezier;

/// How much motion a transition gets. Dense bursts (many rows entering at
/// once) get shorter or no motion: see `MotionBudget`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MotionProfile {
    #[default]
    Standard,
    Compact,
    Minimal,
}

impl MotionProfile {
    /// Entrance duration (`--motion-enter*-duration`).
    pub const fn enter(self) -> Duration {
        match self {
            MotionProfile::Standard => ENTER_STANDARD,
            MotionProfile::Compact => ENTER_COMPACT,
            MotionProfile::Minimal => ENTER_MINIMAL,
        }
    }

    /// Rise of an entering element in pixels (`--transcript-enter-offset`):
    /// denser bursts travel less, so a burst reads as one arrival.
    pub const fn enter_rise(self) -> f32 {
        match self {
            MotionProfile::Standard => ENTER_RISE_PX,
            MotionProfile::Compact => ENTER_RISE_PX / 2.,
            MotionProfile::Minimal => 0.,
        }
    }

    /// Exit duration (`--motion-exit*-duration`).
    pub const fn exit(self) -> Duration {
        match self {
            MotionProfile::Standard => EXIT_STANDARD,
            MotionProfile::Compact | MotionProfile::Minimal => EXIT_COMPACT,
        }
    }

    /// Height spring response, ≈99% settled (`height-spring.ts`).
    pub const fn spring_response_ms(self) -> f32 {
        match self {
            MotionProfile::Standard => 280.,
            MotionProfile::Compact => 160.,
            MotionProfile::Minimal => 120.,
        }
    }
}

pub const ENTER_STANDARD: Duration = Duration::from_millis(180);
pub const ENTER_COMPACT: Duration = Duration::from_millis(120);
pub const ENTER_MINIMAL: Duration = Duration::from_millis(90);
pub const EXIT_STANDARD: Duration = Duration::from_millis(120);
pub const EXIT_COMPACT: Duration = Duration::from_millis(90);
/// Content swap crossfade.
pub const CROSSFADE: Duration = Duration::from_millis(180);
/// Freshly revealed streaming text (`--motion-stream-fade-duration`).
pub const STREAM_FADE: Duration = Duration::from_millis(220);
pub const SHIMMER_PERIOD: Duration = Duration::from_millis(2600);
pub const CARET_PERIOD: Duration = Duration::from_millis(1100);
pub const SPINNER_PERIOD: Duration = Duration::from_millis(900);
/// One fade out and back of a working status dot (Tailwind's `animate-pulse`).
pub const PULSE_PERIOD: Duration = Duration::from_millis(2000);
/// A control sliding in from its edge (`transition:edge` in the activity
/// island: Svelte's `slide` on x at 0.8 of `--motion-enter-duration`).
pub const EDGE_SLIDE: Duration = Duration::from_millis(144);
/// A bar growing into the panel above it (`ExpandingBar`).
pub const BAR_GROW: Duration = Duration::from_millis(260);
/// A control growing into a toolbar (the composer's Stop: `revealAction`).
pub const TOOLBAR_REVEAL: Duration = Duration::from_millis(180);
/// The run activity row opening and closing (`RunActivitySlot`'s
/// `transition-[grid-template-rows] duration-300 ease-out`).
pub const ACTIVITY_REVEAL: Duration = Duration::from_millis(300);

/// A phone's sheet, or a dialog that is a page there, coming up from the bottom
/// and going down again.
pub const SHEET_ENTER: Duration = Duration::from_millis(280);
pub const SHEET_LEAVE: Duration = Duration::from_millis(170);
/// A phone's page sliding over the one before it, or off it.
pub const PAGE_TURN: Duration = Duration::from_millis(300);
/// The other tab of a phone's page fading in.
pub const PAGE_SWAP: Duration = Duration::from_millis(140);

/// Rise of a standard entrance, in pixels (`translateY(0.25rem)`); see
/// `MotionProfile::enter_rise`.
pub const ENTER_RISE_PX: f32 = 4.;

/// `--motion-enter-easing`.
pub const ENTER: CubicBezier = CubicBezier::new(0.2, 0.8, 0.2, 1.);
/// CSS `ease-out`.
pub const EASE_OUT: CubicBezier = CubicBezier::new(0., 0., 0.58, 1.);
/// Tailwind's default transition easing, used by the web's opacity
/// transitions (the user bubble's skin crossfade).
pub const STANDARD: CubicBezier = CubicBezier::new(0.4, 0., 0.2, 1.);
/// CSS `ease-in` (`--motion-exit-easing`).
pub const EASE_IN: CubicBezier = CubicBezier::new(0.42, 0., 1., 1.);
/// The shimmer's `cubic-bezier(0.4, 0, 0.6, 1)`.
pub const SHIMMER_EASING: CubicBezier = CubicBezier::new(0.4, 0., 0.6, 1.);

/// Tool fold absorb (`ToolFoldRow.svelte`, `absorb-flight.ts`): the card a
/// fold takes in shrinks away, its one-line header grows in, and in a closed
/// group a chip flies to the group icon, which bumps as it lands.
pub const ABSORB_OUT: Duration = Duration::from_millis(380);
pub const ABSORB_IN: Duration = Duration::from_millis(320);
pub const ABSORB_FLIGHT: Duration = Duration::from_millis(560);
pub const ABSORB_LAND: Duration = Duration::from_millis(360);
/// The fold count rolling up as a call lands (in, then the old number out).
pub const COUNT_ROLL_IN: Duration = Duration::from_millis(260);
pub const COUNT_ROLL_OUT: Duration = Duration::from_millis(200);
/// Svelte's `cubicOut`.
pub const CUBIC_OUT: CubicBezier = CubicBezier::new(0.33, 1., 0.68, 1.);
/// Quadratic ease-in-out (the absorb chip's flight).
pub const EASE_IN_OUT: CubicBezier = CubicBezier::new(0.45, 0., 0.55, 1.);
/// `cubic-bezier(0.22, 1, 0.36, 1)`: the landing bump and ring.
pub const EMPHASIZED_OUT: CubicBezier = CubicBezier::new(0.22, 1., 0.36, 1.);
