//! Asking the daemon to speak.

use futures::channel::mpsc::unbounded;
use nerve_client::DaemonTarget;
use nerve_client::contracts::SpeechSynthesizeRequest;

use super::player::Chunks;

/// Runs a request on its own thread: it blocks for as long as the text takes
/// to synthesize. Dropping the receiver ends it at the next sentence.
pub(super) fn speak(target: DaemonTarget, request: SpeechSynthesizeRequest) -> Chunks {
    let (tx, rx) = unbounded();
    std::thread::spawn(move || {
        let result = nerve_client::synthesize(&target, &request, |chunk| {
            match tx.unbounded_send(Ok(chunk)) {
                Ok(()) => std::ops::ControlFlow::Continue(()),
                Err(_) => std::ops::ControlFlow::Break(()),
            }
        });
        if let Err(e) = result {
            let _ = tx.unbounded_send(Err(format!("{e:#}")));
        }
    });
    rx
}
