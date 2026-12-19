//! Motion primitives (docs/proposals/native-transcript.md, "Motion
//! primitives"). Pure logic (`Spring`, `CubicBezier`, `Tween`, `MotionBudget`,
//! `RevealPacer`, `ChunkFade`) is clock-free and unit-tested; the elements
//! (`AnimatedSize`, `Presence`, `Crossfade`, `Shimmer`, `Caret`, `Spinner`)
//! read `App::reduce_motion()` and snap or hold still when it is set.
//! Durations and easings are the named tokens in `tokens`.

mod budget;
mod caret;
mod easing;
mod fade;
mod presence;
mod reveal;
mod shimmer;
mod size;
mod spinner;
mod spring;
mod tokens;
mod tween;

pub use budget::{Allocation, Entrance, EntranceLedger, MotionBudget};
pub use caret::Caret;
pub use easing::{CubicBezier, linear};
pub use fade::{ChunkFade, FadeSegment, MAX_FRESH_CHUNKS};
pub use presence::{
    Crossfade, CrossfadeFrame, CrossfadeState, Presence, PresenceFrame, PresenceList, PresenceState,
};
pub use reveal::{RevealPacer, char_to_byte, reveal_boundary, reveal_prefix};
pub use shimmer::Shimmer;
pub use size::{AnimatedSize, SizeFrame, SizeState};
pub use spinner::Spinner;
pub use spring::{MAX_STEP_MS, Spring};
pub use tokens::*;
pub use tween::{Tween, TweenFrame};
