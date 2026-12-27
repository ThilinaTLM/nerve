//! Android's notifications, in place of the desktop's notifier
//! (`attention/system.rs`): one per conversation, and a tap opens it.

use std::collections::HashSet;

use futures::channel::mpsc;
use gpui::App;

use super::Host;
use crate::attention::system::{Notification, Response};

/// What the app asks of Android (`nerve-android`).
pub trait Notifications {
    /// Posts one, replacing the one with the same tag.
    fn show(&self, tag: &str, title: &str, body: &str, urgent: bool);
    fn withdraw(&self, tag: &str);
    /// The user lets Nerve show notifications.
    fn allowed(&self) -> bool;
    /// Asks for the permission, unless the user was asked before.
    fn ask(&self);
    /// Asks, or opens Android's settings if the user was asked before.
    fn manage(&self);
}

/// Where taps go: to the [`Notifier`] that posted the notification, or, when
/// an earlier process did, to the workspace as a link to the conversation.
pub(super) struct Taps {
    posted: HashSet<String>,
    responses: Option<mpsc::UnboundedSender<Response>>,
    links: mpsc::UnboundedSender<String>,
    /// Until the workspace opens.
    pub links_out: Option<mpsc::UnboundedReceiver<String>>,
}

impl Taps {
    pub fn new() -> Self {
        let (links, links_out) = mpsc::unbounded();
        Self {
            posted: HashSet::new(),
            responses: None,
            links,
            links_out: Some(links_out),
        }
    }

    pub fn tapped(&mut self, tag: String) {
        match &self.responses {
            Some(responses) if self.posted.remove(&tag) => {
                let _ = responses.unbounded_send(Response::Clicked(tag));
            }
            _ => {
                let _ = self.links.unbounded_send(tag);
            }
        }
    }
}

pub struct Notifier;

impl Notifier {
    pub fn new(responses: mpsc::UnboundedSender<Response>, cx: &mut App) -> Self {
        cx.global_mut::<Host>().taps.responses = Some(responses);
        Self
    }

    pub fn show(&mut self, notification: Notification, cx: &mut App) {
        let host = cx.global_mut::<Host>();
        let Notification {
            tag,
            title,
            body,
            urgent,
        } = notification;
        if host.notifications.allowed() {
            host.notifications.show(&tag, &title, &body, urgent);
            host.taps.posted.insert(tag);
        } else if let Some(responses) = &host.taps.responses {
            let _ = responses.unbounded_send(Response::Failed(tag));
        }
    }

    pub fn withdraw(&mut self, tag: &str, cx: &mut App) {
        let host = cx.global_mut::<Host>();
        host.taps.posted.remove(tag);
        host.notifications.withdraw(tag);
    }

    /// Android counts the notifications itself.
    pub fn count(&mut self, _: u32, _: &mut App) {}

    pub fn close(&mut self) {}
}
