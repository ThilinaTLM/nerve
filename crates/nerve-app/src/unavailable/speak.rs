//! No speech in a browser yet; without a player its controls stay hidden.

use futures::channel::mpsc::unbounded;
use nerve_client::DaemonTarget;
use nerve_client::contracts::SpeechSynthesizeRequest;

use super::player::Chunks;

/// A reading that ends at once.
pub(super) fn speak(_: DaemonTarget, _: SpeechSynthesizeRequest) -> Chunks {
    unbounded().1
}
