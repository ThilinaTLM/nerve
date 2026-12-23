//! Read aloud: assistant messages, Markdown previews and the voice preview of
//! Settings, spoken by the daemon's local speech model.
//!
//! - [`speakable`]: Markdown to what is said, with the source of each sentence.
//! - [`pieces`]: long text in several requests, and skipping.
//! - [`player`]: the app's one reading at a time.
//! - [`follow`]: keeping the sentence being read in view.

pub mod follow;
mod pieces;
pub mod player;
#[cfg_attr(target_family = "wasm", path = "../unavailable/speak.rs")]
mod speak;
mod speakable;
mod timeline;

use gpui::{App, AppContext as _, Entity, Global};

pub use pieces::Start;
pub use player::{Content, Phase, ReadingState, Source, SpeechPlayer};

use crate::hub::Hub;

struct GlobalPlayer(Entity<SpeechPlayer>);

impl Global for GlobalPlayer {}

/// Creates the app's player; the workspace calls it once.
pub fn init(hub: &Entity<Hub>, cx: &mut App) {
    let player = cx.new(|cx| SpeechPlayer::new(hub.clone(), cx));
    cx.set_global(GlobalPlayer(player));
}

/// The app's player; `None` in the preview binaries, which have no daemon.
pub fn player(cx: &App) -> Option<Entity<SpeechPlayer>> {
    cx.try_global::<GlobalPlayer>().map(|p| p.0.clone())
}
