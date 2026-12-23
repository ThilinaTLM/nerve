//! Sends and forks in flight, and the last failed command of each
//! conversation.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{Context, Task};

use crate::model::assign;

/// How long the status bar offers a fork that finished out of view.
const FORKED_OFFER: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct SendState {
    sending: bool,
    /// Source conversations with a fork in flight.
    forking: HashSet<String>,
    /// A fork that finished while its source was not in view (id, title).
    forked: Option<(String, String)>,
    forked_clear: Option<Task<()>>,
    /// The last failed command by conversation or draft id.
    errors: HashMap<String, String>,
}

impl SendState {
    pub fn sending(&self) -> bool {
        self.sending
    }

    pub fn is_forking(&self, conversation_id: &str) -> bool {
        self.forking.contains(conversation_id)
    }

    pub fn any_forking(&self) -> bool {
        !self.forking.is_empty()
    }

    /// The title of the fork the status bar offers to open.
    pub fn forked_title(&self) -> Option<&str> {
        self.forked.as_ref().map(|(_, title)| title.as_str())
    }

    /// The last failed command of a conversation or draft, until dismissed or
    /// its next send.
    pub fn error(&self, id: &str) -> Option<&str> {
        self.errors.get(id).map(String::as_str)
    }

    /// Starts a send from the conversation or draft `id`.
    pub fn start_sending(&mut self, id: &str, cx: &mut Context<Self>) {
        self.sending = true;
        self.errors.remove(id);
        cx.notify();
    }

    pub fn finish_sending(&mut self, cx: &mut Context<Self>) {
        if assign(&mut self.sending, false) {
            cx.notify();
        }
    }

    pub fn set_error(&mut self, id: &str, error: String, cx: &mut Context<Self>) {
        if self.errors.get(id) != Some(&error) {
            self.errors.insert(id.to_string(), error);
            cx.notify();
        }
    }

    pub fn clear_error(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.errors.remove(id).is_some() {
            cx.notify();
        }
    }

    /// Returns false when the conversation is already being forked.
    pub fn start_fork(&mut self, conversation_id: &str, cx: &mut Context<Self>) -> bool {
        let started = self.forking.insert(conversation_id.to_string());
        if started {
            cx.notify();
        }
        started
    }

    pub fn finish_fork(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        if self.forking.remove(conversation_id) {
            cx.notify();
        }
    }

    /// Offers a finished fork in the status bar for a while.
    pub fn offer_forked(&mut self, id: String, title: String, cx: &mut Context<Self>) {
        self.forked = Some((id, title));
        self.forked_clear = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FORKED_OFFER).await;
            let _ = this.update(cx, |s, cx| {
                s.forked = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Takes the offered fork, to open it.
    pub fn take_forked(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let (id, _) = self.forked.take()?;
        self.forked_clear = None;
        cx.notify();
        Some(id)
    }
}

#[cfg(test)]
#[path = "tests/send_state.rs"]
mod tests;
