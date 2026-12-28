//! What a panel still has to tell the server and what it waits for. One request runs at a
//! time, so that answers arrive in the order of the events. Free of GPUI.

use std::collections::VecDeque;

use nerve_client::contracts::PanelEventKind;
use serde_json::{Map, Value};

/// The next request of a panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Get,
    Event {
        key: String,
        event: PanelEventKind,
        values: Map<String, Value>,
    },
}

#[derive(Default)]
pub struct Session {
    /// A request is on its way.
    working: bool,
    /// The panel looks different on the server.
    stale: bool,
    /// The revision shown.
    revision: u64,
    /// Changed fields that were not sent, and the component of the last one.
    unsent: Map<String, Value>,
    changed: Option<String>,
    /// Fields on their way.
    sent: Map<String, Value>,
    events: VecDeque<(String, PanelEventKind)>,
}

impl Session {
    /// The value of a field that the server does not know yet.
    pub fn local(&self, bind: &str) -> Option<&Value> {
        self.unsent.get(bind).or_else(|| self.sent.get(bind))
    }

    pub fn change(&mut self, key: &str, bind: &str, value: Value) {
        self.unsent.insert(bind.to_owned(), value);
        self.changed = Some(key.to_owned());
    }

    pub fn event(&mut self, key: &str, event: PanelEventKind) {
        self.events.push_back((key.to_owned(), event));
    }

    pub fn refresh(&mut self) {
        self.stale = true;
    }

    /// A notice; one about something already shown is ignored.
    pub fn noticed(&mut self, revision: u64) {
        if revision > self.revision {
            self.stale = true;
        }
    }

    /// Takes the next request. An event carries the fields changed before it.
    pub fn next(&mut self) -> Option<Request> {
        if self.working {
            return None;
        }
        let event = self.events.pop_front().or_else(|| {
            let key = self.changed.take()?;
            Some((key, PanelEventKind::Change))
        });
        let request = if let Some((key, event)) = event {
            self.changed = None;
            self.sent = std::mem::take(&mut self.unsent);
            Request::Event {
                key,
                event,
                values: self.sent.clone(),
            }
        } else if self.stale {
            Request::Get
        } else {
            return None;
        };
        self.stale = false;
        self.working = true;
        Some(request)
    }

    /// The request was answered with this revision, or failed.
    pub fn answered(&mut self, revision: Option<u64>) {
        self.working = false;
        let sent = std::mem::take(&mut self.sent);
        match revision {
            Some(revision) => self.revision = revision,
            // The fields go with the next event.
            None => {
                for (bind, value) in sent {
                    self.unsent.entry(bind).or_insert(value);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/session.rs"]
mod tests;
