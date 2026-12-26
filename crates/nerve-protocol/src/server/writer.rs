//! The one task that writes the socket. Order is the order of sending.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use futures::{Sink, SinkExt};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::{Outbound, Shared};

/// A frame and how many of its bytes count against the buffer budget.
pub type Queued = (Outbound, usize);

pub fn spawn<O>(mut sink: O, shared: Arc<Shared>) -> (mpsc::UnboundedSender<Queued>, JoinHandle<()>)
where
    O: Sink<Outbound> + Send + Unpin + 'static,
{
    let (sender, mut queue) = mpsc::unbounded_channel::<Queued>();
    let task = tokio::spawn(async move {
        while let Some((frame, counted)) = queue.recv().await {
            let close = matches!(frame, Outbound::Close { .. });
            let sent = sink.send(frame).await;
            shared.queued.fetch_sub(counted, Ordering::Relaxed);
            // The socket is gone; the session learns it from its inbound side.
            if close || sent.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    (sender, task)
}
