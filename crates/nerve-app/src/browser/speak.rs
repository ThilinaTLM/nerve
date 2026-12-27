//! Asking the server to speak, from a browser.

use std::ops::ControlFlow;

use futures::channel::mpsc::unbounded;
use nerve_client::DaemonTarget;
use nerve_client::contracts::SpeechSynthesizeRequest;

use super::player::Chunks;

/// Runs a request as a task of the page. Dropping the receiver cancels it at
/// the next sentence.
pub(super) fn speak(target: DaemonTarget, request: SpeechSynthesizeRequest) -> Chunks {
    let (tx, rx) = unbounded();
    wasm_bindgen_futures::spawn_local(async move {
        let result = nerve_client::synthesize(&target, &request, |chunk| {
            match tx.unbounded_send(Ok(chunk)) {
                Ok(()) => ControlFlow::Continue(()),
                Err(_) => ControlFlow::Break(()),
            }
        })
        .await;
        if let Err(e) = result {
            let _ = tx.unbounded_send(Err(format!("{e:#}")));
        }
    });
    rx
}
