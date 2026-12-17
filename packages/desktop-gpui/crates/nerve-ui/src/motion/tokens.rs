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
