//! Memory state. Database jobs read it and stage their changes, which are applied when the
//! job commits, before the next job starts.

use crate::compaction::operations::Operations;
use crate::error::Result;
use crate::ports::BackgroundProcess;
use nerve_contracts::{InteractionResolveResult, ToolApprovalBinding};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock, Weak};
use tokio::sync::{Semaphore, oneshot, watch};
use tokio_util::sync::CancellationToken;

/// Why work was cancelled. Shutdown and discard write nothing afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Stop,
    ForcePush,
    Discard,
    Shutdown,
}

#[derive(Debug, Clone, Default)]
pub struct Cancel {
    pub token: CancellationToken,
    reason: Arc<OnceLock<Reason>>,
}

impl Cancel {
    /// The first reason stays.
    pub fn cancel(&self, reason: Reason) {
        let _ = self.reason.set(reason);
        self.token.cancel();
    }
    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
    pub fn reason(&self) -> Option<Reason> {
        self.reason.get().copied()
    }
}

/// A running loop or standalone compaction of one conversation.
pub(crate) struct Slot {
    pub cancel: Cancel,
    /// Closed when the slot is released.
    pub done: watch::Receiver<()>,
}

/// The one worker of an open tool call.
pub(crate) struct Worker {
    pub cancel: Cancel,
    /// Set when the call was started again while the worker was leaving.
    pub rerun: bool,
    pub done: watch::Receiver<()>,
}

#[derive(Default)]
pub(crate) struct Live {
    pub slots: BTreeMap<String, Slot>,
    /// Conversations that a stop, force push or delete owns: nothing is launched.
    pub stopping: BTreeMap<String, u32>,
    /// Tool calls that are being cancelled: no worker picks them up.
    pub stopping_calls: BTreeSet<String>,
    pub workers: BTreeMap<String, Worker>,
    /// By conversation, while a call holds or awaits a slot.
    pub tool_slots: BTreeMap<String, Weak<Semaphore>>,
    /// Request capture of open calls, by call id.
    pub captures: BTreeMap<String, String>,
    /// The approval binding the user was shown, by call id.
    pub presented: BTreeMap<String, ToolApprovalBinding>,
    /// Execution start of dispatched calls, by call id.
    pub started: BTreeMap<String, String>,
    /// Waiters for the last row of a turn, by conversation and turn.
    pub barriers: BTreeMap<(String, String), Vec<oneshot::Sender<()>>>,
    /// Background commands this engine watches, by bash id.
    pub commands: BTreeMap<String, Arc<dyn BackgroundProcess>>,
    /// Commands of conversations being deleted: they leave no notice.
    pub discarded_commands: BTreeSet<String>,
    /// Sub-agents that `subagent_stop` is stopping: the tool result reports it.
    pub stopped_by_tool: BTreeSet<String>,
    /// Conversations whose creation is still running; closed when it is done.
    pub creating: BTreeMap<String, watch::Receiver<()>>,
    pub compactions: Operations,
    /// Interaction handlers that stopping the call aborts, by call id.
    pub resolving: BTreeMap<String, Cancel>,
    /// The interaction resolution in flight, by call id.
    pub resolutions: BTreeMap<String, Resolution>,
    /// Calls whose settlement is running; closed when it is done.
    pub settlements: BTreeMap<String, watch::Receiver<()>>,
    /// Set for a call that has settled, so that late progress is dropped.
    pub progress: BTreeMap<String, Arc<AtomicBool>>,
    /// The model request in flight, by conversation.
    pub requests: BTreeMap<String, ActiveRequest>,
}

pub(crate) struct Resolution {
    /// The request and the resolution, to join identical requests.
    pub request: String,
    pub result: watch::Receiver<Option<Result<InteractionResolveResult>>>,
}

/// Cancelled by a manual "retry response".
pub(crate) struct ActiveRequest {
    pub token: CancellationToken,
    pub manual_retry: bool,
}
